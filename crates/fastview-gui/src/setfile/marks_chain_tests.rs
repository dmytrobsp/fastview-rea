//! Random chains over records of every revision, data type and code page against what the marks promise (#352, #353): no mark is
//! lost, none goes to another channel or sample, none comes twice, whatever is done to the channels, the history, the files.
//!
//! A mark is told by the colour of its lines, which nothing else uses; a channel by a tag in a field that nothing shows (a merged one by the lane it was), so that neither the names nor the places the program goes by are trusted. What a
//! command may change of the marks is said here in one place, [`chain`]; the undo is compared with what was written down.
//!
//! A long run: `FV_MARKS_RUNS=1000 cargo test -p fastview-gui marks_chain`, one seed: `FV_MARKS_SEED=33`.

use super::new_record_tests::opened as new_file;
use super::SaveHow;
use crate::app::{App, ChanKey, Command, Doc, ValueMode};
use crate::chansel::ChanFlag;
use crate::lanes::MenuCmd;
use crate::marks::model::{Look, Place, Side};
use crate::marks::{Kept, Mark, MarkKind, Under};
use fvb_core::comtrade::{self, DataFormat, Encoding};
use fvb_core::harmonic::{Harm, Norm};
use fvb_core::recset::{CommentKindRec, CommentRec, SetNode};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use ChanKey::{Analog, Computed, Digital};

struct Dice(u64);

impl Dice {
    fn to(&mut self, n: usize) -> usize {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        ((self.0 >> 33) as usize) % n.max(1)
    }
}

/// One mark as it is written down: its channels by their tags, the rest as it is.
#[derive(Debug, Clone, PartialEq)]
struct Line {
    on: Vec<String>,
    samples: Vec<usize>,
    /// Their times from the beginning of the record in the file first opened, or saved as last.
    times: Vec<f64>,
    level: Option<f64>,
    /// The kind without the numbers, the text, the look, the place, the two flags.
    rest: String,
}

type Lines = BTreeMap<[u8; 3], Line>;

fn tag(d: &Doc, k: ChanKey) -> String {
    match (k, d.lane_of_merged(k)) {
        (_, Some(seq)) => format!("L{seq}"),
        (Analog(i), _) => d.osc.analog[i].ccbm.clone(),
        (Digital(i), _) => d.osc.digital[i].phase.clone(),
        (Computed(j), _) => format!("L{}", d.computed[j].seq),
        (ChanKey::Axis(_), _) => unreachable!(),
    }
}

fn lines(d: &Doc) -> Result<Lines, String> {
    let mut out = Lines::new();
    for m in &d.marks {
        if let Some(k) = m.chans().find(|&k| !d.key_resolves(k)) {
            return Err(format!("on no channel {k:?}: {m:?}"));
        }
        if let Some(t) = d.misread(m) {
            return Err(format!("says {t}"));
        }
        let mut bare = m.clone();
        bare.map_samples(&mut |_| 0);
        bare.chans_mut().for_each(|k| *k = Analog(0));
        let level = if let MarkKind::Level { value, .. } = &mut bare.kind { Some(std::mem::take(value)) } else { None };
        let samples = m.samples();
        let t0 = d.osc.time.first().copied().unwrap_or(0.0) + d.front;
        let times = samples.iter().map(|&k| d.osc.time.get(k).copied().unwrap_or(f64::NAN) - t0).collect();
        let line = Line { on: m.chans().map(|k| tag(d, k)).collect(), samples, times, level, rest: format!("{:?} {:?} {:?} {:?} {} {}", bare.kind, bare.text, bare.look, bare.place, bare.locked, bare.hidden) };
        if out.insert(key_of(m), line).is_some() {
            return Err(format!("twice: {m:?}"));
        }
    }
    Ok(out)
}

/// A mark's own colour; a kept one has it in what is kept.
fn key_of(m: &Mark) -> [u8; 3] {
    match &m.kind {
        MarkKind::Kept(k) => {
            let n: u32 = match &**k {
                Kept::Old(r) => r.text.parse().unwrap(),
                Kept::New(n) => n.get_str("No", "").parse().unwrap(),
            };
            [255, (n >> 8) as u8, n as u8]
        }
        _ => m.look.line,
    }
}

/// The channels in the order they are in, with their shown names and tags.
fn channels(d: &Doc) -> Vec<(ChanKey, String, String)> {
    let all = (0..d.osc.analog.len()).map(Analog).chain((0..d.osc.digital.len()).map(Digital)).chain((0..d.computed.len()).map(Computed));
    all.map(|k| (k, d.key_name(k), tag(d, k))).collect()
}

fn set_tag(d: &mut Doc, k: ChanKey, t: &str) {
    match k {
        Analog(i) => d.osc.analog[i].ccbm = t.into(),
        Digital(i) => d.osc.digital[i].phase = t.into(),
        _ => {}
    }
}

/// The document has been read from a file: its channels have the tags of those that were shown by their names, of two that read
/// alike by their order.
fn tags_by_name(d: &mut Doc, was: &[(ChanKey, String, String)]) -> Result<BTreeMap<String, String>, String> {
    let (mut computed, mut seen) = (BTreeMap::new(), BTreeMap::<String, usize>::new());
    for (k, name, now) in channels(d) {
        let nth = seen.entry(name.clone()).or_default();
        let Some((_, _, t)) = was.iter().filter(|w| w.1 == name).nth(*nth) else { return Err(format!("{name} was not there: {was:?}")) };
        *nth += 1;
        if let Computed(_) = k { _ = computed.insert(now, t.clone()) } else { set_tag(d, k, t) }
    }
    Ok(computed)
}

/// What the record's file, the document's, has: the keys of its channels with their tags.
type OfFile = Vec<(String, String)>;

fn of_file(d: &Doc) -> OfFile {
    channels(d).into_iter().filter(|c| !matches!(c.0, Computed(_))).enumerate().map(|(i, c)| (d.file_key(i), c.2)).collect()
}

/// How much later the file's own times are than those the lines have, from the beginning of each.
fn later(d: &Doc) -> f64 {
    d.front - d.own_grid.as_ref().map_or(0.0, |g| g.shift)
}

/// The document with what is pasted put in, as a new record of it has it: its beginning may be an earlier one, and a channel that
/// has got samples has another DC part, which a level over it without DC follows.
fn merged(d: &Doc) -> Doc {
    let mut c = d.clone();
    if !c.pending.is_empty() {
        c.merge_pending().unwrap();
    }
    c
}

/// A formula names a channel that is not there: an opening says so, and has it not.
fn unread(d: &Doc) -> bool {
    let names = d.channel_names();
    d.definition_pairs().iter().any(|(_, f)| super::formula_refs(f).iter().any(|r| super::found(&names, r).is_none()))
}

/// A program that reads `page` where the file does not say it.
fn read_in(path: &Path, page: Encoding) -> App {
    let mut app = super::own_set_tests::new_app();
    if page == Encoding::Koi8r {
        app.encoding = page;
    }
    super::own_set_tests::open(&mut app, path);
    app
}

/// The lines `now` are `was` but for the marks of `but`.
fn same(now: &Lines, was: &Lines, but: &BTreeSet<[u8; 3]>) -> Result<(), String> {
    let cut = |l: &Lines| -> Lines { l.iter().filter(|(k, _)| !but.contains(*k)).map(|(k, v)| (*k, v.clone())).collect() };
    let (now, was) = (cut(now), cut(was));
    let unlike: Vec<String> = now.iter().filter(|(k, v)| was.get(*k).is_none_or(|w| !like(v, w))).map(|(k, v)| format!("NOW {k:?} {v:?}")).chain(was.iter().filter(|(k, v)| now.get(*k).is_none_or(|n| !like(n, v))).map(|(k, v)| format!("WAS {k:?} {v:?}"))).collect();
    if unlike.is_empty() { Ok(()) } else { Err(unlike.join("\n")) }
}

fn like(a: &Line, b: &Line) -> bool {
    (&a.on, &a.samples, a.level.map(f64::to_bits), &a.rest) == (&b.on, &b.samples, b.level.map(f64::to_bits), &b.rest)
}

/// The same at other times, which count from `later` before the old ones' beginning: each sample is the nearest there is to its
/// moment.
fn nearest(d: &Doc, now: &Lines, was: &Lines, later: f64) -> Result<(), String> {
    let t0 = d.osc.time.first().copied().unwrap_or(0.0) + d.front;
    let all: Vec<f64> = d.osc.time.iter().map(|t| t - t0).collect();
    if now.keys().ne(was.keys()) {
        return Err(format!("other marks: {:?}, were {:?}", now.keys(), was.keys()));
    }
    for (k, n) in now {
        let w = &was[k];
        let moved = Line { samples: w.samples.clone(), ..n.clone() };
        if !like(&moved, w) {
            return Err(format!("NOW {n:?}\nWAS {w:?}"));
        }
        for ((&at, &t), &s) in n.times.iter().zip(&w.times).zip(&n.samples) {
            let t = t + later;
            let best = all.iter().map(|x| (x - t).abs()).fold(f64::INFINITY, f64::min);
            if t.is_finite() && (at - t).abs() > best + 1.5e-6 {
                return Err(format!("sample {s} at {at} for {t}, the nearest is {best} away: {n:?}"));
            }
        }
    }
    Ok(())
}

/// What the file `path` of document `d` says of the marks in `now`, read by another program: those in `want` are there, and none
/// that is not in `now`. `exact`: the record is the document's, else its times may be others, which count from `later` before.
fn in_file(path: &Path, page: Encoding, d: &Doc, now: &Lines, want: &BTreeSet<[u8; 3]>, exact: bool, later: f64) -> Result<(), String> {
    let mut b = read_in(path, page);
    if let Some(a) = b.dlg.alert() {
        return Err(format!("alert {a}"));
    }
    let computed = tags_by_name(&mut b.docs[0], &channels(d))?;
    let e = &b.docs[0];
    let mut there = lines(e)?;
    for l in there.values_mut() {
        l.on.iter_mut().for_each(|t| if let Some(was) = computed.get(t) { t.clone_from(was) });
    }
    for (k, l) in &there {
        let Some(w) = now.get(k) else { return Err(format!("not one of them: {l:?}")) };
        if (&l.on, &l.rest) != (&w.on, &w.rest) || exact && l.samples != w.samples {
            return Err(format!("FILE {l:?}\nTAB  {w:?}"));
        }
        let step = (e.osc.time[1] - e.osc.time[0]).abs();
        for (a, t) in l.times.iter().zip(&w.times).filter(|(a, t)| a.is_finite() && t.is_finite() && !exact) {
            // (One that sticks out of the file's record ends with it.)
            let t = t + later;
            let inside = t >= 0.0 && t <= e.osc.time.last().unwrap() - e.osc.time[0];
            if inside && (a - t).abs() > step / 2.0 + 1.5e-6 {
                return Err(format!("at {a}, not {t}: {l:?}\nTAB {w:?}"));
            }
        }
    }
    // A level by what is shown, which the file may have in another unit.
    let of_file = levels(e);
    for (k, b) in levels(d) {
        let Some(a) = of_file.get(&k) else { continue };
        // (As it is kept it is the same but for a formula channel that is one of the record there.)
        let kept = there[&k].level.zip(now[&k].level).is_some_and(|(a, b)| (a - b).abs() <= 1e-9 * b.abs());
        if !kept && (a - b).abs() > 1e-6 * b.abs().max(1e-6) {
            return Err(format!("level {a}, in the tab {b}: {:?}", now[&k]));
        }
    }
    let lost: Vec<_> = want.iter().filter(|k| !there.contains_key(*k)).map(|k| &now[k]).collect();
    if lost.is_empty() { Ok(()) } else { Err(format!("LOST in the file: {lost:?}")) }
}

fn chain(seed: u64, steps: usize, done: &mut BTreeMap<String, usize>) -> Result<(), String> {
    let mut r = Dice(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0x3523_53AA);
    let types = [("ASCII", 1991), ("BINARY", 1991), ("ASCII", 1999), ("BINARY", 1999), ("ASCII", 2013), ("BINARY", 2013), ("BINARY32", 2013), ("FLOAT32", 2013)];
    let (format, rev) = types[r.to(types.len())];
    let dir = tempfile::tempdir().unwrap();
    drop(new_file(dir.path(), format, rev));
    let mut rec: PathBuf = dir.path().join("rec.cfg");
    let page = [Encoding::Cp1251, Encoding::Cp866, Encoding::Koi8r, Encoding::Utf8][r.to(if rev == 2013 { 4 } else { 3 })];
    // («В» and «С» show one letter in 866.)
    let [u, i] = [["Ua", "Ia"], ["Напруга", "Струм"], ["В", "С"]][r.to(3)];
    let text = String::from_utf8(std::fs::read(&rec).unwrap()).unwrap();
    let text = text.replace("1,Ua,", &format!("1,{u},")).replace("2,Ia,", &format!("2,{i},"));
    std::fs::write(&rec, comtrade::encode_text(&text, page)).unwrap();
    if rev == 2013 && r.to(3) == 0 {
        let bytes = comtrade::write_cff(&read_in(&rec, page).docs[0].osc, &Default::default(), page).unwrap();
        std::fs::remove_file(rec.with_extension("dat")).unwrap();
        std::fs::remove_file(&rec).unwrap();
        rec = rec.with_extension("cff");
        std::fs::write(&rec, bytes).unwrap();
    }
    let mut app = read_in(&rec, page);
    for (k, t) in [Analog(0), Analog(1), Analog(2), Digital(0), Digital(1)].into_iter().zip(["a1", "a2", "a3", "d1", "d2"]) { set_tag(&mut app.docs[0], k, t) }
    let mut file = of_file(&app.docs[0]);
    let mut log = vec![format!("{format} {rev} {page:?} {u} {}", rec.display())];
    let (mut made, mut tags) = (0u32, 0u32);
    // Settings of the document at some time, to load.
    let mut sets: Vec<PathBuf> = Vec::new();
    // The marks at every depth of the history.
    let mut sides: Vec<Lines> = vec![Lines::new()];
    // The formula channels deleted in the editor, which no undo brings back.
    let mut dead: BTreeSet<String> = BTreeSet::new();
    macro_rules! fail { ($($a:tt)*) => { return Err(format!("{}\n--- log\n{}", format!($($a)*), log.join("\n"))) } }
    macro_rules! must { ($x:expr, $($a:tt)*) => { match $x { Ok(x) => x, Err(e) => fail!("{}: {e}", format!($($a)*)) } } }
    for _ in 0..steps {
        app.dlg.alerts.clear();
        app.track_settings();
        let d = &app.docs[0];
        let (was, had, depth) = (must!(lines(d), "before"), channels(d), d.undo.len());
        let all: Vec<ChanKey> = had.iter().map(|c| c.0).collect();
        if !all.iter().any(|k| matches!(k, Analog(_))) { break }
        let ready: Vec<ChanKey> = all.iter().copied().filter(|&k| d.takes_marks(k)).collect();
        let (k, n) = (ready[r.to(ready.len())], d.osc.sample_count());
        let name = d.key_name(k);
        let serial = d.serial;
        // What the command may do to the marks: these go, these are others; or all are at other times.
        let mut but: BTreeSet<[u8; 3]> = BTreeSet::new();
        let mut gone: BTreeSet<[u8; 3]> = BTreeSet::new();
        let mut times = false;
        let on = |tags: &BTreeSet<String>| -> BTreeSet<[u8; 3]> { was.iter().filter(|(_, l)| l.on.iter().any(|t| tags.contains(t))).map(|(k, _)| *k).collect() };
        if let Some(l) = log.last() { *done.entry(l.split([' ', '=']).next().unwrap().to_string()).or_default() += 1 }
        let what = match r.to(37) {
            0..=5 => {
                made += 1;
                let color = [1 + (made >> 16) as u8, (made >> 8) as u8, made as u8];
                let (at, to, l) = (r.to(n), r.to(n), ready[r.to(ready.len())]);
                let (a, b) = (d.end_at(k, at), d.end_at(l, to));
                let kind = match r.to(6) {
                    0 | 1 => MarkKind::Interval { a, b, vertical: r.to(2) == 0 },
                    2 => MarkKind::Time { at: a },
                    3 => MarkKind::Text { at: a, frame: r.to(2) == 0, arrow: (r.to(2) == 0).then_some(to) },
                    _ => MarkKind::Level { chan: k, mode: d.mark_mode(k), value: (r.to(2000) as f64 - 1000.0) / 7.0, span: (r.to(3) > 0).then_some((at, to)) },
                };
                let text = ["", "КЗ", "a\n\"b\" <&>", "  \u{1F600} "][r.to(4)];
                let mut m = Mark::new(kind);
                m.text = m.with_words(text);
                (m.look, m.place) = (Look { line: color, dashed: r.to(2) == 0, opacity: r.to(101) as u8 }, Place { line: (r.to(2) == 0).then(|| r.to(1000) as f32 / 1000.0), side: [Side::First, Side::Second][r.to(2)], text: [r.to(99) as f32 / 8.0, -(r.to(99) as f32)] });
                (m.locked, m.hidden) = (r.to(4) == 0, r.to(4) == 0);
                let txt = format!("put {color:?} {:?} on {name}", m.kind);
                app.docs[0].mark_step(|all| all.push(m));
                but.insert(color);
                txt
            }
            6 if !was.is_empty() => {
                // One that another version has left.
                made += 1;
                let node = r.to(2) == 0;
                let n = (made % 65536).to_string();
                let kept = if node {
                    let mut s = SetNode::default();
                    for (a, v) in [("Kind", "Star"), ("Channel", "gone"), ("No", &n), ("From", "7")] { s.set_str(a, v) }
                    Kept::New(s)
                } else {
                    Kept::Old(CommentRec { kind: CommentKindRec::Level { channel: "nobody".into(), y: 1.5, from: 3, to: 9 }, text: n, locked: false, visible: true })
                };
                let m = Mark::new(MarkKind::Kept(Box::new(kept)));
                but.insert(key_of(&m));
                // (There from the beginning, as it is from a file.)
                app.docs[0].mark_step(|all| all.push(m));
                "a kept one".into()
            }
            7..=9 if !d.marks.is_empty() => {
                let (i, to, l) = (r.to(d.marks.len()), r.to(n), ready[r.to(ready.len())]);
                if matches!(d.marks[i].kind, MarkKind::Kept(_)) { continue }
                but.insert(key_of(&d.marks[i]));
                let under = Under { chan: l, mode: d.mark_mode(l), value: (!crate::chandlg::digital_row(d, l)).then_some(0.5) };
                let how = r.to(5);
                let part = 1 + r.to(4) as u8;
                if how == 0 { gone.insert(key_of(&d.marks[i])); }
                app.mark_change(serial, i, how, part, to, under);
                format!("change {i}: {how} {part} {to}")
            }
            10 | 11 => {
                let new = ["", "Їжак", "В", "Напруга, фаза", "日本", "ab\"c", "D1", "x"][r.to(8)];
                let k = all[r.to(all.len())];
                let x = app.rename_channel(0, k, new).is_ok();
                format!("rename {k:?} {new:?} {x}")
            }
            12 => {
                let p = [Encoding::Cp866, Encoding::Cp1251, d.read_enc][r.to(3)];
                app.apply_codepage(0, p);
                format!("page {p:?}")
            }
            13 => {
                let f = [ChanFlag::Invert, ChanFlag::RemoveDc][r.to(2)];
                app.docs[0].selection = [k].into();
                app.dispatch(Command::ToggleFlag(f));
                let norm = [Norm::Absolute, Norm::OfH1, Norm::OfRms][r.to(3)];
                let harm = ValueMode::Harmonic(Harm { n: r.to(6) as u32, periods: 1 + r.to(3) as u32, norm });
                app.dispatch(Command::SetValueMode([ValueMode::Rms, ValueMode::Instant, ValueMode::H1, harm, harm, harm][r.to(6)]));
                format!("flag and mode {name}")
            }
            14 => { app.docs[0].selection = [k].into(); app.run_menu_cmd(0, MenuCmd::Hide); format!("hide {name}") }
            15 => {
                app.docs[0].selection = (0..3).map(|_| ready[r.to(ready.len())]).collect();
                app.run_menu_cmd(0, if r.to(2) == 0 { MenuCmd::Combine } else { MenuCmd::Split });
                "combine".into()
            }
            16 | 17 if d.can_delete(&[k]) && had.len() > 4 => {
                let deps = r.to(2) == 0;
                app.delete_channels(0, &[k], deps);
                let now: BTreeSet<String> = channels(&app.docs[0]).into_iter().map(|c| c.2).collect();
                let dead: BTreeSet<String> = had.iter().map(|c| c.2.clone()).filter(|t| !now.contains(t)).collect();
                if !dead.contains(&tag_in(&had, k)) { fail!("{name} is not deleted") }
                gone = on(&dead);
                format!("delete {name} {deps}")
            }
            18 | 19 if had.len() < 14 && d.can_duplicate(&[k]) => {
                app.duplicate_channels(0, &[k]);
                let old: BTreeSet<&String> = had.iter().map(|c| &c.1).collect();
                for (c, name, _) in channels(&app.docs[0]) {
                    if !old.contains(&name) { tags += 1; set_tag(&mut app.docs[0], c, &format!("c{tags}")) }
                }
                format!("duplicate {name}")
            }
            20 | 21 if had.len() < 12 && d.pending.is_empty() => {
                if r.to(2) == 0 {
                    let other = tempfile::tempdir().unwrap();
                    let rate = [500, 1000, 2000][r.to(3)];
                    super::own_set_tests::open(&mut app, &super::own_set_tests::record(other.path(), "other", rate, 600, "o"));
                    app.docs[1].selection = [Analog(0), Digital(0)].into();
                    app.active = Some(1);
                    app.copy_channels_for_merge();
                    app.close_doc_now(1);
                    app.active = Some(0);
                    app.track_settings();
                } else {
                    if matches!(k, Computed(_)) { continue }
                    app.docs[0].selection = [k].into();
                    app.copy_channels_for_merge();
                }
                app.docs[0].selection = [all[r.to(all.len())]].into();
                app.paste_channels_for_merge();
                if r.to(2) == 0 { app.docs[0].set_merge_offset((r.to(400) as f64 - 200.0) / 1700.0) }
                "paste".into()
            }
            22 | 23 if !d.pending.is_empty() => { app.merge_records(); times = true; "merge".into() }
            24 => { let _ = app.apply_file_rate(0, ["1000", "1250"][r.to(2)]); "rate".into() }
            25 | 26 if had.len() < 14 && !name.contains('"') && !matches!(k, Digital(_)) => {
                made += 1;
                let f = [format!("\"{name}\"*2"), format!("\"{name}\"*3[kV]"), format!("Mod:(\"{name}\")")][r.to(3)].clone();
                let x = app.append_computed(&[(format!("K{made}"), f.clone())]);
                format!("formula K{made}={f} {}", x.is_some())
            }
            27 if matches!(k, Computed(_)) && !d.computed.iter().any(|c| c.formula != crate::merge_ui::PENDING && super::formula_refs(&c.formula).contains(&name.to_lowercase())) => {
                // In the formula editor: outside the history.
                let Computed(j) = k else { unreachable!() };
                let seq = d.computed[j].seq;
                gone = on(&[format!("L{seq}")].into());
                app.docs[0].removing_channels(|d| d.computed.retain(|c| c.seq != seq));
                app.docs[0].channels_changed();
                dead.insert(format!("L{seq}"));
                format!("editor deletes {name}")
            }
            28 | 29 => {
                // Back by some steps, and as often as not to where it was.
                let down = 1 + r.to(depth.max(1));
                let back = r.to(3) > 0;
                let mut now = depth;
                let mut there: BTreeSet<[u8; 3]> = was.keys().copied().collect();
                for _ in 0..down.min(depth) {
                    app.undo();
                    app.track_settings();
                    now -= 1;
                    let l = must!(lines(&app.docs[0]), "undo to {now} of {depth}");
                    there = walked(&there, &sides, now + 1, now, &dead);
                    if let Err(e) = undone(&l, &sides, now, &there, &dead, &tags_of(&app.docs[0])) { log.push(format!("undo {down}")); fail!("UNDO to {now} of {depth}: {e}") }
                    there = l.keys().copied().collect();
                }
                while back && now < depth {
                    app.redo();
                    app.track_settings();
                    now += 1;
                    let l = must!(lines(&app.docs[0]), "redo to {now} of {depth}");
                    there = walked(&there, &sides, now - 1, now, &dead);
                    if let Err(e) = undone(&l, &sides, now, &there, &dead, &tags_of(&app.docs[0])) { log.push(format!("undo {down}")); fail!("REDO to {now} of {depth}: {e}") }
                    there = l.keys().copied().collect();
                }
                sides.truncate(now + 1);
                let l = must!(lines(&app.docs[0]), "undone");
                sides[now] = l;
                log.push(format!("undo {} redo {back}", down.min(depth)));
                continue;
            }
            30 if !unread(d) => {
                let (target, x) = (app.docs[0].rec_path.clone().unwrap(), app.save_settings(0).is_ok());
                log.push(format!("save {x}"));
                let d = &app.docs[0];
                let now = must!(lines(d), "saved");
                must!(same(&now, &was, &but), "SAVE");
                // A record that is not the one in the file has there what is the file's.
                let own = !d.unlike_file().any();
                let want: BTreeSet<[u8; 3]> = if own { now.keys().copied().collect() } else {
                    let len = d.own_grid.as_ref().map_or(f64::INFINITY, |g| g.time.last().unwrap() - g.time[0]);
                    let mine = |l: &Line| l.on.iter().all(|t| file.iter().any(|f| f.1 == *t)) && l.times.iter().all(|t| t + later(d) >= 0.0 && t + later(d) <= len);
                    now.iter().filter(|(k, l)| k[0] != 255 && mine(l)).map(|(k, _)| *k).collect()
                };
                if own { must!(in_file(&target, page, d, &now, &want, true, 0.0), "SAVED") } else { must!(in_own_file(&target, page, &file, &now, &want, later(d)), "SAVED PARAMETERS") }
                continue;
            }
            31 if !unread(d) => {
                made += 1;
                let types: Vec<DataFormat> = match rev { 2013 => vec![DataFormat::Ascii, DataFormat::Int16, DataFormat::Int32, DataFormat::Float32], _ => vec![DataFormat::Ascii, DataFormat::Int16] };
                let to = dir.path().join(format!("as{made}.{}", if rev == 2013 && r.to(2) == 0 { "cff" } else { "cfg" }));
                let mut kind = d.osc.file_type();
                if r.to(2) == 0 { kind.data = types[r.to(types.len())] }
                let new = merged(d);
                let (level, front) = (levels(&new), new.front);
                let x = app.save_doc_with(0, &to, SaveHow { file: kind, complex: Default::default() });
                if let Err(e) = x { fail!("save as: {e}") }
                log.push(format!("save as {}", to.display()));
                // The pasted channels have been merged by it, and the formula channels are channels of the record.
                let d = &mut app.docs[0];
                let computed = must!(tags_by_name(d, &had), "AS");
                if !computed.is_empty() { fail!("a formula channel is left") }
                let now = must!(lines(d), "saved as");
                let [a, b] = [&now, &was].map(|l| l.iter().map(|(k, l)| (*k, Line { level: None, ..l.clone() })).collect::<Lines>());
                must!(nearest(d, &a, &b, front - d.front), "SAVE AS");
                let after = levels(d);
                for (k, v) in &level {
                    if (after[k] - v).abs() > 1e-4 * v.abs().max(1e-3) { fail!("SAVE AS, level {k:?}: {} was {v}", after[k]) }
                }
                let want = now.keys().copied().collect();
                must!(in_file(&to, page, d, &now, &want, true, 0.0), "THE NEW FILE");
                file = of_file(d);
                sides = if d.undo.is_empty() { vec![now] } else {
                    let n = d.undo.len();
                    let mut s = sides.split_off(sides.len() - n - 1);
                    s[n] = now;
                    s
                };
                continue;
            }
            32 if !unread(d) => {
                // Packed and opened elsewhere.
                let out = tempfile::tempdir().unwrap();
                let zip = super::archive_tests::archived(&mut app, &out.path().join("the.zip"));
                let names = super::archive_tests::unpack(&zip, out.path());
                let file = names.iter().find(|n| n.ends_with(".cfg") || n.ends_with(".cff")).unwrap();
                log.push("archive".into());
                let d = &app.docs[0];
                let now = must!(lines(d), "packed");
                must!(same(&now, &was, &but), "ARCHIVE of the tab");
                let want = now.keys().copied().collect();
                // (KOI8-R is the program's setting here as there.)
                let new = merged(d);
                must!(in_file(&out.path().join(file), page, &new, &now, &want, d.pending.is_empty(), new.front), "ARCHIVE");
                continue;
            }
            33 if !unread(d) && !d.unlike_file().any() && d.pending.is_empty() => {
                if app.save_settings(0).is_err() { continue }
                let path = app.docs[0].rec_path.clone().unwrap();
                log.push("reopen".into());
                let mut b = read_in(&path, page);
                let computed = must!(tags_by_name(&mut b.docs[0], &had), "REOPEN");
                let mut now = must!(lines(&b.docs[0]), "reopened");
                let real = now.clone();
                now.values_mut().flat_map(|l| l.on.iter_mut()).for_each(|t| if let Some(w) = computed.get(t) { t.clone_from(w) });
                must!(same(&now, &was, &but), "REOPENED");
                app = b;
                sides = vec![real];
                continue;
            }
            34 => {
                made += 1;
                let mut t = d.set.tree.clone();
                d.store_settings(&mut t, false);
                let to = dir.path().join(format!("set{made}.set"));
                std::fs::write(&to, t.to_file_bytes()).unwrap();
                sets.push(to);
                format!("note settings {made}")
            }
            35 | 36 if !sets.is_empty() => {
                let set = &sets[r.to(sets.len())];
                let keys: Vec<(String, String)> = of_file(d);
                app.load_settings_from(0, set);
                // (The copies of the file come in the place of those there were: one of the same key is the same one.)
                let d = &mut app.docs[0];
                let now: Vec<ChanKey> = channels(d).into_iter().map(|c| c.0).filter(|k| !matches!(k, Computed(_))).collect();
                for (i, &k) in now.iter().enumerate() {
                    if !d.copied(k) || d.lane_of_merged(k).is_some() { continue }
                    let key = d.file_key(i);
                    let t = keys.iter().find(|o| o.0 == key).map_or_else(|| { tags += 1; format!("c{tags}") }, |o| o.1.clone());
                    set_tag(d, k, &t);
                }
                let there: BTreeSet<String> = channels(d).into_iter().map(|c| c.2).collect();
                gone = on(&had.iter().map(|c| c.2.clone()).filter(|t| !there.contains(t)).collect());
                format!("load {}", set.file_name().unwrap().to_string_lossy())
            }
            _ => continue,
        };
        log.push(what);
        app.track_settings();
        let d = &app.docs[0];
        let now = must!(lines(d), "after");
        if let Some(k) = gone.iter().find(|k| now.contains_key(*k)) { fail!("GOES NOT: {:?}", now[k]) }
        let without: Lines = was.iter().filter(|(k, _)| !gone.contains(*k)).map(|(k, l)| (*k, l.clone())).collect();
        if times { must!(nearest(d, &now, &without, 0.0), "AT OTHER TIMES") } else { must!(same(&now, &without, &but), "CHANGED") }
        if !now.keys().all(|k| was.contains_key(k) || but.contains(k)) { fail!("FROM NOWHERE") }
        let steps = d.undo.len();
        if steps < depth { fail!("a step is gone") }
        // (A merge after a step of the channels or of the marks has two.)
        while sides.len() <= steps { sides.push(sides[sides.len() - 1].clone()) }
        sides.truncate(steps + 1);
        sides[steps] = now.clone();
        // The first undo of a merge gives back the rate alone: the marks stay at the new times.
        if times { sides[steps - 1] = now.clone() }
        // Undone at once it is as before.
        if steps > depth && (!times || steps > depth + 1) && r.to(2) == 0 {
            for _ in depth..steps { app.undo(); app.track_settings() }
            must!(same(&must!(lines(&app.docs[0]), "undone at once"), &was, &BTreeSet::new()), "UNDONE AT ONCE");
            for _ in depth..steps { app.redo(); app.track_settings() }
            must!(same(&must!(lines(&app.docs[0]), "redone at once"), &now, &BTreeSet::new()), "REDONE AT ONCE");
        }
    }
    Ok(())
}

fn tags_of(d: &Doc) -> BTreeSet<String> {
    channels(d).into_iter().map(|c| c.2).collect()
}

/// Which marks are there at depth `to` of the history, when `there` were at `from`, the one beside it: what the step put or deleted
/// comes and goes, but for one on a channel of `dead`, which cannot come. What it changed stays, whether its other side can be had or not.
fn walked(there: &BTreeSet<[u8; 3]>, sides: &[Lines], from: usize, to: usize, dead: &BTreeSet<String>) -> BTreeSet<[u8; 3]> {
    let (a, b) = (&sides[from], &sides[to]);
    let alive = |l: &Line| !l.on.iter().any(|t| dead.contains(t));
    let stays = there.iter().filter(|k| b.contains_key(*k));
    let comes = b.iter().filter(|(k, l)| alive(l) && a.get(*k).is_none_or(|w| !like(w, l))).map(|x| x.0);
    stays.chain(comes).copied().collect()
}

/// The marks at depth `at` of the history are `there`, each as it is written down for that depth; one that is on a channel of `dead`
/// there, or has been on one, is as it is at some depth, and never on that channel. `tags`: of the channels there are.
fn undone(now: &Lines, sides: &[Lines], at: usize, there: &BTreeSet<[u8; 3]>, dead: &BTreeSet<String>, tags: &BTreeSet<String>) -> Result<(), String> {
    let on_dead = |l: &Line| l.on.iter().any(|t| dead.contains(t));
    let astray: BTreeSet<[u8; 3]> = there.iter().filter(|k| sides.iter().filter_map(|s| s.get(*k)).any(on_dead)).copied().collect();
    // (One that stands elsewhere than it is written down may go with a channel that a step deletes again.)
    let may_go = |k: &[u8; 3]| astray.contains(k) && sides.iter().filter_map(|s| s.get(k)).flat_map(|l| &l.on).any(|t| !dead.contains(t) && !tags.contains(t));
    if now.keys().any(|k| !there.contains(k)) || there.iter().any(|k| !now.contains_key(k) && !may_go(k)) {
        return Err(format!("marks {:?}, not {there:?}", now.keys()));
    }
    let as_ever = |k: &[u8; 3], l: &Line| !on_dead(l) && sides.iter().filter_map(|s| s.get(k)).any(|w| (&w.on, &w.rest) == (&l.on, &l.rest));
    if let Some(k) = astray.iter().find(|k| now.get(*k).is_some_and(|l| !as_ever(k, l))) {
        return Err(format!("a mark that was on a deleted channel: {:?}", now[k]));
    }
    let want: Lines = sides[at].iter().filter(|(k, _)| there.contains(*k)).map(|(k, l)| (*k, l.clone())).collect();
    same(now, &want, &astray)
}

fn tag_in(had: &[(ChanKey, String, String)], k: ChanKey) -> String {
    had.iter().find(|c| c.0 == k).unwrap().2.clone()
}

/// The levels as they are shown, in the unit without a prefix. Not over a channel without its DC part in a record with the time
/// another one has added: there it has 0, and in the file the nearest number that its scale has, so that its mean is another one.
fn levels(d: &Doc) -> BTreeMap<[u8; 3], f64> {
    let no_dc = |k: ChanKey| match k { Analog(i) => d.chans[i].remove_dc, Computed(j) => d.computed[j].remove_dc, _ => false };
    let more = d.unlike_file().any();
    d.marks.iter().filter(|m| !more || !m.chans().any(no_dc)).filter_map(|m| if let MarkKind::Level { chan, mode, value, .. } = m.kind { Some((key_of(m), d.shown_level(chan, mode, value) * if mode.percent() { 1.0 } else { d.own_quantity_scale(chan) })) } else { None }).collect()
}

/// [`in_file`] for a file that is not the document's record: its channels have the names of the file.
fn in_own_file(path: &Path, page: Encoding, file: &OfFile, now: &Lines, want: &BTreeSet<[u8; 3]>, later: f64) -> Result<(), String> {
    let mut b = read_in(path, page);
    for (i, (k, _, _)) in channels(&b.docs[0]).into_iter().filter(|c| !matches!(c.0, Computed(_))).enumerate() {
        let t = file.iter().find(|f| f.0 == b.docs[0].file_key(i)).map_or("a copy", |f| &f.1);
        set_tag(&mut b.docs[0], k, t);
    }
    let e = &b.docs[0];
    let there = lines(e)?;
    let step = (e.osc.time[1] - e.osc.time[0]).abs();
    for (k, l) in &there {
        let Some(w) = now.get(k) else { return Err(format!("not one of them: {l:?}")) };
        if l.rest != w.rest || l.on.iter().zip(&w.on).any(|(a, b)| file.iter().any(|f| f.1 == *b) && a != b) {
            return Err(format!("FILE {l:?}\nTAB  {w:?}"));
        }
        for (a, t) in l.times.iter().zip(&w.times).filter(|(a, t)| a.is_finite() && t.is_finite() && want.contains(k)) {
            if (a - t - later).abs() > step / 2.0 + 1.5e-6 { return Err(format!("at {a}, not {t}: {l:?}\nTAB {w:?}")) }
        }
    }
    let lost: Vec<_> = want.iter().filter(|k| !there.contains_key(*k)).map(|k| &now[k]).collect();
    if lost.is_empty() { Ok(()) } else { Err(format!("LOST: {lost:?}")) }
}

impl App {
    /// What the user does to mark `i`: 0 deletes it, 1 locks it, 2 gives it other words, else part `part` is dragged.
    fn mark_change(&mut self, serial: u64, i: usize, how: usize, part: u8, to: usize, under: Under) {
        let d = self.docs.iter_mut().find(|d| d.serial == serial).unwrap();
        d.mark_step(|all| match how {
            0 => _ = all.remove(i),
            1 => all[i].locked ^= true,
            2 => all[i].text = all[i].with_words(&format!("words {to}")),
            _ => {
                all[i].drag(part, to, Some(under));
                all[i].normalise();
            }
        });
    }
}

#[test]
fn random_chains_of_marks() {
    let number = |n: &str| std::env::var(n).ok().and_then(|v| v.parse::<u64>().ok());
    let seeds: Vec<u64> = number("FV_MARKS_SEED").map_or_else(|| (0..number("FV_MARKS_RUNS").unwrap_or(40)).map(|s| s + number("FV_MARKS_FIRST").unwrap_or(0)).collect(), |s| vec![s]);
    let (mut failed, mut count) = (Vec::new(), BTreeMap::new());
    for &s in &seeds {
        let done = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| chain(s, 40, &mut count))).unwrap_or_else(|e| Err(format!("PANIC {:?}", e.downcast_ref::<String>().cloned().or(e.downcast_ref::<&str>().map(|s| s.to_string())))));
        if let Err(e) = done { failed.push((e.lines().count(), format!("seed {s}: {e}"))) }
    }
    println!("{count:?}");
    failed.sort();
    let told: Vec<String> = failed.iter().take(6).map(|f| f.1.chars().take(6000).collect()).collect();
    assert!(failed.is_empty(), "{} of {} failed\n{}", failed.len(), seeds.len(), told.join("\n=======\n"));
}
