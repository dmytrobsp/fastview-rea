//! Random documents against what the undo history promises (#607, #638, #556): a step undone at once leaves everything as it
//! was, redone as it made it; the way to the beginning and back gives the same; what is no step is left alone; and in any
//! state the values are what a fresh calculation gives, no two channels have one name, no computed one the name a channel of
//! the record has in the file, and nothing names a channel that is not there.
//!
//! Hiding, showing again and renaming are steps (#655). Half of the new names are some the document has had before, in any
//! letter case: names the history holds (#674). Every other record has Cyrillic names in UTF-8 or KOI8-R, which «Кодування», no
//! step, shows in another page. So are the marks' changes (#352, #353).
//!
//! A run of some seconds is part of the suite. A long one: `FV_HISTORY_RUNS=1000 cargo test -p fastview-gui history_model`,
//! each kind in `FV_HISTORY_PARTS` side by side (one without it); `FV_HISTORY_SEED=33` repeats one run.

use super::delete_tests::{open, opened, record};
use super::order_tests::{name, rows};
use crate::app::{App, ChanKey, Command, Doc, HVizir, NamePart, TimeUnit, UndoStep, ValueMode};
use crate::marks::{Mark, MarkKind};
use crate::lanecmd::HideKind;
use crate::lanes::{AxisCmd, MenuCmd};
use crate::timeaxis::AxisZero;
use eframe::egui::Color32;
use fvb_core::comtrade::{decode_bytes, encode_text, Encoding};
use fvb_core::harmonic::{Harm, Norm};
use std::collections::{BTreeMap, BTreeSet};
use ChanKey::{Analog, Computed, Digital};

/// A number for a series, the same for series that differ by rounding only.
fn h(v: &[f64]) -> u64 {
    v.iter().fold(v.len() as u64, |h, x| (h ^ if x.is_nan() { 7 } else { (x * 1e6).round() as i64 as u64 }).wrapping_mul(0x100000001b3).rotate_left(5))
}

/// Everything, as labelled lines.
fn all(d: &Doc) -> Vec<String> {
    let mut v: Vec<String> = Vec::new();
    for (i, a) in d.osc.analog.iter().enumerate() {
        let c = &d.chans[i];
        v.push(format!("A{i} {} key {} {}/{} n{} {:x} rate {} fl {:x} vis {} inv {} mode {:?} prim {} col {:?} {} nc {:?} {:?} win {:?} ht {:?} raw {:?}", a.id, d.file_key(i), a.primary, a.secondary, a.samples.len(), h(&a.samples), a.own_rate, h(&d.flagged.analog[i].samples), c.visible, c.invert, c.mode, c.primary, c.custom_color.then_some(c.color), c.custom_color, c.name_color, c.name_style, c.window, c.height, d.name_raw.get(2 + i)));
    }
    for (i, a) in d.osc.digital.iter().enumerate() {
        let f = d.dig(i);
        v.push(format!("D{i} {} key {} n{} {} vis {} inv {} nc {:?} {:?} col {:?}", a.id, d.file_key(d.osc.analog.len() + i), a.samples.len(), a.samples.iter().filter(|b| **b).count(), d.digital_visible.get(i).copied().unwrap_or(true), f.invert, f.name_color, f.name_style, f.color));
    }
    for c in &d.computed {
        // (A name may be written in another letter case after a way down and up.)
        v.push(format!("C {} seq {} key {:?} = {} kept {} raw {:x} s {:x} n{} {} mode {:?} inv {} vis {} col {:?} {:?} win {:?} ht {:?} before {:?}", c.name, c.seq, c.key, c.formula.to_lowercase(), c.kept, h(&c.raw), h(&c.samples), c.samples.len(), c.own_rate, c.mode, c.invert, c.visible, c.custom_color.then_some(c.color), c.name_style, c.window, c.height, c.before.filter(|&k| d.key_resolves(k)).map(|k| name(d, k))));
    }
    v.push(format!("rows {:?}", d.row_order().into_iter().map(|k| name(d, k)).collect::<Vec<_>>()));
    v.push(format!("drawn {:?}", rows(d)));
    v.push(format!("groups {:?}", groups(d)));
    v.push(format!("axes {:?}", d.axes.iter().map(|a| (&a.name, a.unit, a.visible)).collect::<Vec<_>>()));
    v.push(format!("loose {:?} order {:?}", d.loose_defs, d.def_order));
    v.push(format!("pend {:?} off {}", d.pending.iter().map(|p| p.name().to_string()).collect::<Vec<_>>(), d.merge_offset));
    v.push(format!("rate {} {} n{} t{:x} sel {:?} front {} diff {:?} gone {}", d.osc.rate_r, d.osc.sample_rate, d.osc.time.len(), h(&d.osc.time), d.correction_channel().map(|k| name(d, k)), d.front, d.rec_diff, d.gone.len()));
    v.extend(d.marks.iter().map(|m| format!("mark {}", m.told(d))));
    v.extend((0..2).map(|n| format!("hviz {n} {:?}", d.hviz[n].chan.map(|k| (name(d, k), d.hviz[n].value, d.hviz[n].shown)))));
    v.push(format!("roles {:?} {:?}", d.analysis.u_abc.map(|i| i.map(|i| d.osc.analog[i].id.clone())), d.analysis.i_abc.map(|i| i.map(|i| d.osc.analog[i].id.clone()))));
    v.push(format!("panel {:?} y {}", d.panel_w, d.y_analog));
    // (The section of a channel deleted from the record says how it was at any time before.)
    let gone: Vec<String> = d.gone.iter().map(|g| format!(" name=\"{}\"", g.key())).collect();
    v.extend(d.settings_print().lines().filter(|l| !gone.iter().any(|g| l.contains(g))).map(|l| format!("set {}", if l.contains("CalculatedChannels") { l.to_lowercase() } else { l.to_string() })));
    v
}

fn groups(d: &Doc) -> Vec<Vec<String>> {
    let mut by: BTreeMap<u32, Vec<String>> = BTreeMap::new();
    for k in d.kind0_order() {
        if let Some(g) = d.group_of(k) {
            by.entry(g).or_default().push(name(d, k));
        }
    }
    let mut v: Vec<Vec<String>> = by.into_values().map(|mut g| { g.sort(); g }).collect();
    v.sort();
    v
}

thread_local! {
    /// What the status line has said of this run's undos and redos: who was called otherwise, and how.
    static TOLD: std::cell::RefCell<Vec<(String, String)>> = const { std::cell::RefCell::new(Vec::new()) };
    /// A formula was left without its channel, and has the values from before: a name given later, or back, makes it one over a
    /// channel again, with that one's values from the next evaluation on, and it goes with that channel. Only what is not the
    /// formulas' is compared then.
    static UNREAD: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// The code page has been switched: a mark that a rename leaves without its channel says the channel's name as it read then,
    /// and after the way down and up as it reads now. (The marks that have their channels are compared still.)
    static PAGED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// A formula channel that a mark is on, on a side of some step, has been deleted in the editor: the mark stays where it is when
    /// that side cannot be had, so that the way down and up may leave it elsewhere. The marks are not compared then.
    static ASTRAY: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// A formula over a channel that is not there.
fn without_channel(d: &Doc) -> Option<String> {
    let names = d.channel_names();
    let unread = |f: &str| super::formula_refs(f).iter().any(|r| super::found(&names, r).is_none());
    d.definition_pairs().into_iter().find(|(_, f)| unread(f)).map(|d| d.0)
}

/// A computed channel that gave way to one of the record keeps its new name.
fn by_old_names(v: &[String]) -> Vec<String> {
    let told = TOLD.with_borrow(|t| t.clone());
    let of_formulas = |l: &String| UNREAD.get() && ["C ", "rows", "drawn", "groups", "loose", "set"].iter().any(|s| l.starts_with(s));
    v.iter()
        .filter(|l| !(ASTRAY.get() && (l.starts_with("mark ") || l.starts_with("set") && [" Kind=", "name=\"Run", "name=\"Marks\""].iter().any(|s| l.contains(s)))))
        .filter(|l| !of_formulas(l) && !(PAGED.get() && l.starts_with("set") && l.contains("<category channel")))
        .map(|l| {
            if told.is_empty() { l.clone() } else { told.iter().rev().fold(l.to_lowercase(), |l, (old, new)| l.replace(&new.to_lowercase(), &old.to_lowercase())) }
        })
        .collect()
}

/// Without the numbers a merge may give anew (#637): `soft`.
fn diff(now: &[String], was: &[String], soft: bool) -> Vec<String> {
    let (now, was) = (&by_old_names(now)[..], &by_old_names(was)[..]);
    let cut = |v: &[String]| -> Vec<String> {
        v.iter().filter(|l| !soft || !(l.starts_with("rows") || l.starts_with("drawn"))).map(|l| if l.starts_with("set") { l.split(' ').filter(|w| !["laneorder=", "order=", "before="].iter().any(|a| w.to_lowercase().starts_with(a))).collect::<Vec<_>>().join(" ") } else { l.clone() }).collect()
    };
    let (mut n, mut w) = (cut(now), cut(was));
    // A visor whose channel went with a step is put away; the way back does not place it again.
    let visors = |v: &mut Vec<String>| -> Vec<String> { let (a, b): (Vec<_>, Vec<_>) = std::mem::take(v).into_iter().partition(|l| l.starts_with("hviz")); *v = b; a };
    let (a, b) = (visors(&mut n), visors(&mut w));
    let lost = a.iter().zip(&b).filter(|(a, b)| a != b && !a.ends_with("None")).map(|(a, b)| format!("NOW {a}\nWAS {b}")).collect::<Vec<_>>();
    if !lost.is_empty() { return lost; }
    if n == w { return Vec::new(); }
    let mut out: Vec<String> = n.iter().filter(|l| !w.contains(l)).map(|l| format!("NOW {l}")).chain(w.iter().filter(|l| !n.contains(l)).map(|l| format!("WAS {l}"))).collect();
    if out.is_empty() && TOLD.with_borrow(|t| t.is_empty()) { out.push("order of lines only".into()); }
    out
}

fn kind(s: &UndoStep) -> &'static str {
    match s { UndoStep::Record(_) => "Record", UndoStep::View(_) => "View", UndoStep::Settings(_) => "Settings", UndoStep::Delete(_) => "Delete", UndoStep::Marks(_) => "Marks" }
}

/// What is no step, by what tells the channels apart: the ratios, the flags, the rows of values, the diagrams they are on.
fn loose(d: &Doc) -> BTreeMap<String, String> {
    let mut m = BTreeMap::new();
    let ids = d.record_idents(false);
    for (k, id) in ids {
        let v = match k {
            Analog(i) => {
                let (a, c) = (&d.osc.analog[i], &d.chans[i]);
                format!("{}/{} {} {} {} {:?} {:?}", a.primary, a.secondary, c.invert, c.remove_dc, c.adc_counts, c.stats, (c.on_freq, c.on_vector, c.on_circle))
            }
            Digital(i) => format!("{} {}", d.dig(i).invert, d.dig(i).remove_dc),
            _ => continue,
        };
        m.insert(format!("{id:?}"), v);
    }
    for c in &d.computed {
        m.insert(format!("C {}", c.seq), format!("{} {} {} {:?} {:?}", c.invert, c.remove_dc, c.adc_counts, c.stats, (c.on_freq, c.on_vector, c.on_circle)));
    }
    m
}

/// An undo (`back`) or a redo, which leaves what is no step alone, and the names of the channels that stay, unless it is of a
/// rename or the status line says so. A settings load has them all from its file.
fn step(app: &mut App, back: bool) -> Result<(), String> {
    let di = app.active.unwrap();
    let d = &app.docs[di];
    let last = if back { d.undo.last() } else { d.redo.last() };
    let (k, rename) = (kind(last.unwrap()), matches!(last, Some(UndoStep::View(crate::lanesize::ViewStep::Name(_)))));
    let called = |d: &Doc| -> BTreeMap<String, String> {
        let record = d.record_idents(false).into_iter().map(|(k, id)| (format!("{id:?}"), name(d, k)));
        record.chain(d.computed.iter().map(|c| (format!("C {}", c.seq), c.name.clone()))).collect()
    };
    let (was, names, selected) = (loose(d), called(d), selection(d));
    let drawn: BTreeSet<String> = d.row_order().into_iter().filter(|&k| d.lane_visible(k)).map(|k| selection_id(d, k)).collect();
    app.status.clear();
    if back { app.undo() } else { app.redo() }
    let d = &app.docs[di];
    let now = selection(d);
    let shown = |w: &String| d.row_order().into_iter().any(|k| d.lane_visible(k) && selection_id(d, k) == *w);
    if now.iter().any(|n| !selected.contains(n) || drawn.contains(n) && !shown(n)) || selected.iter().any(|w| !now.contains(w) && shown(w)) {
        return Err(format!("SELECTION, {k} back {back}: was {selected:?} now {now:?}"));
    }
    TOLD.with_borrow_mut(|t| {
        let all = app.status.split_once(": ").map_or("", |s| s.1).split("», «").map(|p| p.trim_matches(['«', '»']).split_once("» → «"));
        t.extend(all.flatten().map(|(a, b)| (a.to_string(), b.to_string())));
    });
    if k == "Settings" { return Ok(()) }
    let (now, names_now) = (loose(d), called(d));
    for (key, v) in &was {
        match now.get(key) {
            Some(n) if n != v => return Err(format!("STAYS NOT, {k} back {back}: {key} was {v} now {n}")),
            None if k == "View" => return Err(format!("GONE by a view step: {key}")),
            _ => {}
        }
    }
    let other: Vec<_> = names.iter().filter(|(key, n)| names_now.get(*key).is_some_and(|m| m != *n)).collect();
    let told = other.iter().filter(|(key, n)| app.status.contains(&format!("«{n}» → «{}»", names_now[*key]))).count();
    if other.len() - told > usize::from(rename) { return Err(format!("CALLED OTHERWISE, {k} back {back}: {other:?}, told «{}»", app.status)); }
    Ok(())
}

fn selection_id(d: &Doc, k: ChanKey) -> String {
    match k {
        Computed(j) => format!("C {}", d.computed[j].seq),
        ChanKey::Axis(id) => format!("axis {id}"),
        k => format!("{:?}", d.record_idents(false).into_iter().find(|x| x.0 == k).map(|x| x.1)),
    }
}

fn selection(d: &Doc) -> Vec<String> {
    d.selection.iter().map(|&k| selection_id(d, k)).collect()
}

struct Rnd(u64);
impl Rnd {
    fn n(&mut self, n: usize) -> usize {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((self.0 >> 33) as usize) % n.max(1)
    }
}

/// What must hold in any state.
fn sane(app: &mut App, di: usize) -> Result<(), String> {
    let d = &app.docs[di];
    let n = d.osc.sample_count();
    for (j, c) in d.computed.iter().enumerate() {
        let shown = d.series_of(ChanKey::Computed(j)).len();
        if c.formula != crate::merge_ui::PENDING && (c.samples.len() != n || shown != n) { return Err(format!("{} has {} of {n}, shown {shown}, {:?}", c.name, c.samples.len(), c.mode)); }
    }
    let mut names: Vec<String> = d.osc.analog.iter().map(|a| a.id.clone()).chain(d.osc.digital.iter().map(|a| a.id.clone())).chain(d.computed.iter().map(|c| c.name.clone())).collect();
    let len = names.len();
    names.sort();
    names.dedup();
    if names.len() != len { return Err(format!("TWICE one name: {:?}", d.osc.analog.iter().map(|a| a.id.clone()).chain(d.computed.iter().map(|c| c.name.clone())).collect::<Vec<_>>())); }
    for g in groups(d) { if g.len() < 2 { return Err(format!("group {g:?}")); } }
    for &k in &d.selection { if !d.key_resolves(k) { return Err(format!("selection {k:?}")); } }
    let low = |n: &str| n.trim_end().to_lowercase();
    let file: Vec<String> = d.hidden_file_names().into_iter().chain(d.record_idents(false).into_iter().map(|(k, _)| d.original_name(k).unwrap_or_else(|| name(d, k)))).map(|n| low(&n)).collect();
    for n in d.computed.iter().filter(|c| super::is_formula(c)).flat_map(|c| [&c.name, c.def_name()].map(String::from)).chain(d.loose_defs.iter().map(|l| l.0.clone())) {
        if file.contains(&low(&n)) { return Err(format!("{n} is a name in the file")); }
    }
    for h in d.hviz { if h.chan.is_some_and(|k| !d.key_resolves(k)) { return Err("hviz".into()); } }
    let ro = d.row_order();
    let set: BTreeSet<ChanKey> = ro.iter().copied().collect();
    if set.len() != ro.len() || ro.len() != d.osc.analog.len() + d.osc.digital.len() + d.computed.len() + d.axes.len() { return Err(format!("rows {ro:?}")); }
    // Evaluated anew it is the same.
    let was: Vec<(String, u64)> = d.computed.iter().filter(|c| super::is_formula(c)).map(|c| (format!("{}={}", c.name, c.formula), h(&c.samples))).collect();
    let d = &mut *app.docs[di];
    if let Some(m) = d.marks.iter().find(|m| !m.chans().all(|k| d.key_resolves(k))) { return Err(format!("mark {m:?}")); }
    if let Some(t) = d.marks.iter().find_map(|m| d.misread(m)) { return Err(format!("a mark says {t}")); }
    let analog = (0..d.osc.analog.len()).map(|i| h(&d.flagged.analog[i].samples)).collect::<Vec<_>>();
    d.flag_channels();
    if (0..d.osc.analog.len()).map(|i| h(&d.flagged.analog[i].samples)).ne(analog) { return Err("STALE signals".into()); }
    if d.loose_defs.is_empty() && !UNREAD.get() {
        let p = d.primary_values();
        if d.run_batch(p).is_ok() {
            let now: Vec<(String, u64)> = d.computed.iter().filter(|c| super::is_formula(c)).map(|c| (format!("{}={}", c.name, c.formula), h(&c.samples))).collect();
            if now != was { return Err(format!("STALE values: {:?}", was.iter().zip(&now).filter(|(a, b)| a != b).collect::<Vec<_>>())); }
        }
    }
    Ok(())
}

/// A new name: a fresh one, or one the document has had, in any letter case.
fn some_name(r: &mut Rnd, had: &[String], made: usize) -> String {
    if had.is_empty() || r.n(2) == 0 { return format!("N{made}") }
    let n = had[r.n(had.len())].clone();
    match r.n(3) { 0 => n.to_lowercase(), 1 => n.to_uppercase(), _ => n }
}

fn editor(app: &mut App, f: impl FnOnce(&mut Vec<(String, String)>)) -> bool {
    app.formula_page_open();
    f(&mut app.formula_page.rows);
    app.formula_page.dirty = true;
    app.fp_update();
    app.fp_apply();
    let ok = app.dlg.alert().is_none();
    app.dlg.alerts.clear();
    ok
}

/// Whether a channel has the name, in any letter case.
fn d_has(d: &Doc, n: &str) -> bool {
    d.channel_names().iter().any(|c| c.0.to_lowercase() == n.to_lowercase())
}

/// [`opened`] with Cyrillic names in `e`.
fn cyrillic(e: Encoding) -> (App, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let path = record(dir.path(), "own");
    let mut cfg = decode_bytes(&std::fs::read(&path).unwrap(), Encoding::Cp1251);
    for (latin, name) in [("Ua", "Ша"), ("Ub", "Шб"), ("Uc", "Шв"), ("Ia", "Струм ф"), ("D0", "Пуск"), ("D1", "Д√"), ("D2", "ДБ")] {
        cfg = cfg.replace(&format!(",{latin},"), &format!(",{name},"));
    }
    // (A mark at the beginning says UTF-8; KOI8-R is the program's setting.)
    let mut bytes = if e == Encoding::Utf8 { b"\xEF\xBB\xBF".to_vec() } else { Vec::new() };
    bytes.extend(encode_text(&cfg, e));
    std::fs::write(&path, bytes).unwrap();
    let mut app = App::new();
    app.persist = false;
    let was = std::mem::replace(&mut app.encoding, e);
    open(&mut app, &path);
    app.encoding = was;
    assert_eq!((app.docs[0].read_enc, app.docs[0].osc.analog[1].id.as_str()), (e, "Шб"));
    (app, dir)
}

struct Opt { merges: bool, loads: bool, saves: bool, nonsteps: bool, ops: usize }

fn run(seed: u64, o: &Opt) -> Result<(), String> {
    TOLD.with_borrow_mut(Vec::clear);
    UNREAD.set(false);
    PAGED.set(false);
    ASTRAY.set(false);
    let mut r = Rnd(777u64.wrapping_add(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15)));
    let encoding = [None, None, Some(Encoding::Utf8), Some(Encoding::Koi8r)][(seed % 4) as usize];
    let (mut app, dir) = match encoding {
        None => opened(),
        Some(e) => cyrillic(e),
    };
    let [ub, uc] = [1, 2].map(|i| app.docs[0].osc.analog[i].id.clone());
    let other = tempfile::tempdir().unwrap();
    let p2 = record(other.path(), "second");
    open(&mut app, &p2);
    app.active = Some(0);
    app.track_settings();
    let set = dir.path().join("other.set");
    app.append_computed(&[("L".into(), format!("\"{ub}\"*3"))]).unwrap();
    // (The load calls a channel otherwise.)
    crate::chandlg::rename(&mut app.docs[0], Analog(2), "Bus").unwrap();
    let mut t = app.docs[0].set.tree.clone();
    app.docs[0].store_settings(&mut t, false);
    std::fs::write(&set, t.to_file_bytes()).unwrap();
    crate::chandlg::rename(&mut app.docs[0], Analog(2), "").unwrap();
    app.docs[0].undo.clear();
    let mut had: Vec<String> = vec!["Bus".into(), uc, ub];
    let begin = all(&app.docs[0]);
    let mut log: Vec<String> = Vec::new();
    let mut made = 0;
    let mut touched = false;
    macro_rules! fail { ($($a:tt)*) => { return Err(format!("{}\n--- log\n{}", format!($($a)*), log.join("\n"))) } }
    for _ in 0..o.ops {
        let di = app.active.unwrap();
        let second = all(&app.docs[1 - di]);
        app.track_settings();
        let d = &app.docs[di];
        let chans: Vec<ChanKey> = d.row_order().into_iter().filter(|k| k.is_channel()).collect();
        let k = chans[r.n(chans.len())];
        let n = name(d, k);
        let before = all(d);
        let steps = d.undo.len();
        let serial = d.serial;
        let mut nonstep = false;
        if !n.contains('"') && !had.contains(&n) { had.push(n.clone()) }
        let what = match r.n(47) {
            0..=2 => {
                let rs = crate::lanes::lane_layout(d);
                if rs.is_empty() { continue }
                let keys: Vec<ChanKey> = (0..1 + r.n(3)).map(|_| rs[r.n(rs.len())].key).collect();
                let slot = r.n(rs.len() + 1);
                let txt = format!("drag {:?} to {slot}", keys.iter().map(|&k| name(d, k)).collect::<Vec<_>>());
                app.lane_step(serial, |d| { d.move_lanes(&keys, slot); });
                txt
            }
            3 => { let ht = 60.0 + r.n(200) as f32; app.lane_step(serial, |d| d.set_lane_heights(&[vec![k]], ht)); format!("height {n} {ht}") }
            4 => { let hi = 5.0 + r.n(99) as f64; app.lane_step(serial, |d| { d.set_shown_window(k, -hi, hi); }); format!("limits {n} {hi}") }
            5 | 6 if d.can_delete(&[k]) => { let dep = r.n(2) == 0; app.delete_channels(di, &[k], dep); format!("delete {n} dep {dep}") }
            7 | 8 if chans.len() < 20 => { app.duplicate_channels(di, &[k]); format!("duplicate {n}") }
            9 => { made += 1; let t = format!("t{made}"); let (on, z) = (r.n(3) > 0, [AxisZero::Start, AxisZero::Trigger][r.n(2)]); app.axis_step(di, |d| { d.selection = [k].into(); d.add_axis(&t, TimeUnit::Milli, z, on); }); format!("axis {t} by {n} {on}") }
            10 if !d.axes.is_empty() => {
                let a = &d.axes[r.n(d.axes.len())];
                let (id, an) = (a.id, a.name.clone());
                let c = [AxisCmd::Delete, AxisCmd::Hide, AxisCmd::Unit(TimeUnit::Sec)][r.n(3)];
                let txt = format!("axis {an} {c:?}");
                app.docs[di].selection.clear();
                app.run_menu_cmd(di, MenuCmd::Axis(id, c));
                txt
            }
            11 | 12 => {
                let v: Vec<ChanKey> = d.kind0_order().into_iter().filter(|&k| d.lane_visible(k)).collect();
                if v.is_empty() { continue }
                let sel: BTreeSet<ChanKey> = (0..2 + r.n(2)).map(|_| v[r.n(v.len())]).collect();
                let txt = format!("combine {:?}", sel.iter().map(|&k| name(d, k)).collect::<Vec<_>>());
                app.docs[di].selection = sel;
                app.run_menu_cmd(di, MenuCmd::Combine);
                txt
            }
            13 => { app.docs[di].selection = [k].into(); app.run_menu_cmd(di, MenuCmd::Split); format!("split {n}") }
            14 => { let c = Color32::from_rgb(r.n(200) as u8, 1, 2); app.docs[di].selection = [k].into(); let nm = r.n(2) == 0; app.docs[di].lane_step(|d| if nm { d.set_name_color_selected(c) } else { d.set_color_selected(c) }); format!("colour {n}") }
            15 => { app.docs[di].selection = [k].into(); app.toggle_name_part(di, [NamePart::Bold, NamePart::Italic][r.n(2)]); format!("format {n}") }
            16 if o.merges => { let _ = app.apply_file_rate(di, ["1000", "1250", "2000"][r.n(3)]); "rate".into() }
            17 if o.merges && d.pending.is_empty() && d.osc.analog.len() < 12 => {
                let from = if r.n(2) == 0 { di } else { 1 - di };
                let list: Vec<ChanKey> = app.docs[from].row_order().into_iter().filter(|k| matches!(k, Analog(_) | Digital(_))).collect();
                let f = list[r.n(list.len())];
                let txt = format!("paste {} of {from} by {n}", name(&app.docs[from], f));
                app.active = Some(from);
                app.docs[from].selection = [f].into();
                app.copy_channels_for_merge();
                app.active = Some(di);
                app.docs[di].selection = if r.n(3) == 0 { BTreeSet::new() } else { [k].into() };
                app.paste_channels_for_merge();
                txt
            }
            18 | 19 if o.merges && !d.pending.is_empty() => { app.merge_records(); "merge".into() }
            20 if o.loads && di == 0 => { app.load_settings_from(di, &set); "load".into() }
            21 if o.saves => {
                let x = app.save_settings(di).is_ok();
                format!("save {x}")
            }
            22 if o.saves && r.n(2) == 0 && d.pending.is_empty() => {
                made += 1;
                let p = dir.path().join(format!("as{made}.cfg"));
                let x = app.save_doc_to(di, &p);
                touched = true;
                format!("save as {x:?}")
            }
            23 | 37 | 38 => {
                made += 1;
                let nn = if r.n(4) == 0 && d.original_name(k).is_some() { String::new() } else { some_name(&mut r, &had, made) };
                // (A pasted lane is not called as the load calls a channel: nothing keeps the two apart then.)
                if matches!(k, Computed(_)) && nn.to_lowercase() == "bus" { continue }
                let x = match k {
                    Analog(i) if r.n(2) == 0 => { app.finish_rename(di, i, &nn, true); app.dlg.alert().is_some() }
                    k => app.rename_channel(di, k, &nn).is_err(),
                };
                format!("rename {n} «{nn}» refused {x}")
            }
            24 if o.nonsteps => { let Analog(i) = k else { continue }; nonstep = true; let p = 1.0 + r.n(9) as f64; let d = &mut app.docs[di]; d.osc.analog[i].primary = p; d.osc.analog[i].secondary = 2.0; d.batch_makes_rows = true; app.recompute_doc(di); format!("ratio {n} {p}") }
            25 if o.nonsteps => { nonstep = true; let f = [crate::chansel::ChanFlag::Invert, crate::chansel::ChanFlag::RemoveDc][r.n(2)]; app.docs[di].selection = [k].into(); app.dispatch(Command::ToggleFlag(f)); format!("{f:?} {n}") }
            26 if o.nonsteps => { nonstep = true; app.docs[di].selection = [k].into(); app.dispatch(Command::SetValueMode([ValueMode::Rms, ValueMode::Instant, ValueMode::H1, ValueMode::Harmonic(Harm { n: 2, periods: 1, norm: Norm::OfRms })][r.n(4)])); format!("mode {n}") }
            27 | 39 => {
                let sel: BTreeSet<ChanKey> = (0..1 + r.n(3)).map(|_| chans[r.n(chans.len())]).filter(|&k| d.lane_visible(k)).collect();
                let txt = format!("hide {:?}", sel.iter().map(|&k| name(d, k)).collect::<Vec<_>>());
                app.docs[di].selection = sel;
                app.run_menu_cmd(di, MenuCmd::Hide);
                txt
            }
            40 => {
                let kind = [HideKind::Analog, HideKind::Digital, HideKind::Unchanged][r.n(3)];
                let cmd = match r.n(3) { 0 => Command::SetHidden(kind, r.n(2) == 0), _ => Command::HideLanes(kind) };
                let txt = format!("{cmd:?}");
                app.dispatch(cmd);
                txt
            }
            41 | 42 => { let all = r.n(5) == 0; crate::chandlg::undoable(&mut app.docs[di], |d| if all { crate::chandlg::toggle_column(d, 1) } else { crate::chandlg::toggle_cell(d, k, 1) }); format!("the window's box of {n}, all {all}") }
            44 if o.nonsteps && encoding.is_some() && di == 0 => {
                nonstep = true;
                let page = [Encoding::Cp866, Encoding::Cp1251, d.read_enc][r.n(3)];
                PAGED.set(true);
                app.apply_codepage(0, page);
                format!("page {page:?}")
            }
            43 if o.nonsteps => {
                // (By the quick analysis' way.)
                nonstep = true;
                made += 1;
                if !matches!(k, Analog(_)) || n.contains('"') { continue }
                let nn = some_name(&mut r, &had, made);
                let x = app.append_computed(&[(nn.clone(), format!("\"{n}\"*3")), (format!("Y{made}"), format!("\"{nn}\"*2"))]);
                format!("quick {nn} over {n}: {x:?}")
            }
            28 | 29 if o.nonsteps => {
                nonstep = true;
                made += 1;
                if !matches!(k, Analog(_) | Computed(_)) || n.contains('"') || matches!(k, Computed(j) if d.computed[j].formula == crate::merge_ui::PENDING) { continue }
                let nn = some_name(&mut r, &had, made);
                let f = format!("\"{n}\"*{}", 1 + r.n(5));
                // (The name as the editor takes it.)
                app.formula_page_open();
                app.formula_page.rows.push((format!("New{made}"), f.clone()));
                app.formula_page.edit = Some((app.formula_page.rows.len() - 1, 0, nn.clone()));
                app.fp_commit_edit();
                let taken = d_has(&app.docs[di], &nn);
                if app.formula_page.alert.take().is_some() || taken { log.push(format!("make {nn} refused")); continue }
                let x = editor(&mut app, |rows| rows.push((nn.clone(), f.clone())));
                format!("make {nn}={f} {x}")
            }
            30 if o.nonsteps => {
                nonstep = true;
                let Some(src) = d.osc.analog.get(r.n(d.osc.analog.len())).map(|a| a.id.clone()) else { continue };
                let i = r.n(9);
                let mut who = String::new();
                let x = editor(&mut app, |rows| if let Some(rw) = rows.get_mut(i) { rw.1 = format!("\"{src}\"*7"); who = rw.0.clone(); });
                format!("change {who} over {src} {x}")
            }
            31 if o.nonsteps => {
                nonstep = true;
                let i = r.n(6);
                let mut who = String::new();
                let seqs: Vec<u64> = d.computed.iter().map(|c| c.seq).collect();
                let mut x = editor(&mut app, |rows| if i < rows.len() { who = rows.remove(i).0; });
                // (As often as not what is computed from it goes with it; else the evaluation stops at that.)
                if r.n(2) == 0 {
                    while let Some(over) = without_channel(&app.docs[di]) { x = editor(&mut app, |rows| rows.retain(|r| r.0 != over)); }
                }
                let d = &app.docs[di];
                let gone = |s: &u64| !d.computed.iter().any(|c| c.seq == *s);
                if seqs.iter().filter(|s| gone(s)).any(|&s| d.undo.iter().chain(&d.redo).any(|u| matches!(u, UndoStep::Marks(m) if m.is_on(super::Chan::Computed(s))))) { ASTRAY.set(true) }
                format!("editor deletes {who} {x}")
            }
            32 => {
                // Down and up again: the same.
                let depth = 1 + r.n(app.docs[di].undo.len().max(1));
                let was_rows = (before.clone(), app.docs[di].undo.len());
                let mut down = Vec::new();
                for _ in 0..depth {
                    if app.docs[di].undo.is_empty() { break }
                    let view = matches!(app.docs[di].undo.last(), Some(UndoStep::View(_)));
                    let rename = matches!(app.docs[di].undo.last(), Some(UndoStep::View(crate::lanesize::ViewStep::Name(_))));
                    let text = |c: &crate::app::Computed| if rename { format!("{} {:x}", c.seq, h(&c.raw)) } else { format!("{} {} {} {:x}", c.name, c.seq, c.formula, h(&c.raw)) };
                    let was: Vec<String> = app.docs[di].computed.iter().map(text).collect();
                    let kd = kind(app.docs[di].undo.last().unwrap());
                    log.push(format!("  undo {kd}"));
                    if let Err(e) = step(&mut app, true) { fail!("{e}") }
                    app.track_settings();
                    if view {
                        let now: Vec<String> = app.docs[di].computed.iter().map(text).collect();
                        if now != was { fail!("view step touched the computed: {was:?} {now:?}") }
                    }
                    down.push(all(&app.docs[di]));
                    if let Err(e) = sane(&mut app, di) { fail!("after undo {kd}: {e}") }
                }
                while app.docs[di].undo.len() < was_rows.1 {
                    let kd = kind(app.docs[di].redo.last().unwrap());
                    log.push(format!("  redo {kd}"));
                    if let Err(e) = step(&mut app, false) { fail!("{e}") }
                    app.track_settings();
                    if let Err(e) = sane(&mut app, di) { fail!("after redo {kd}: {e}") }
                }
                let x = diff(&all(&app.docs[di]), &was_rows.0, o.merges || o.loads);
                if !x.is_empty() { fail!("ROUNDTRIP {depth}: {}", x.join("\n")) }
                continue;
            }
            33 if r.n(3) > 0 => {
                // Undone for good, others to come.
                if app.docs[di].undo.is_empty() { continue }
                log.push(format!("  undo {} stays", kind(app.docs[di].undo.last().unwrap())));
                if let Err(e) = step(&mut app, true) { fail!("{e}") }
                if let Err(e) = sane(&mut app, di) { fail!("after undo: {e}") }
                if r.n(2) == 0 { continue }
                log.push("  tab".into());
                continue;
            }
            33 => { app.active = Some(1 - di); app.track_settings(); log.push("  tab".into()); continue }
            34 | 35 if d.takes_marks(k) => {
                let (a, b) = (chans[r.n(chans.len())], r.n(300));
                let c = match r.n(4) {
                    0 if !matches!(k, Digital(_)) => MarkKind::Level { chan: k, mode: d.mark_mode(k), value: 1.0, span: Some((b, b + 9)) },
                    1 => MarkKind::moment(k, b),
                    2 => MarkKind::Text { at: d.end_at(k, b), frame: true, arrow: Some(b + 3) },
                    _ => MarkKind::area(k, if d.takes_marks(a) { a } else { k }, b, b + 9),
                };
                let txt = format!("mark {c:?} on {n}");
                app.docs[di].mark_step(|m| m.push(Mark::new(c)));
                txt
            }
            45 | 46 if !d.marks.is_empty() => {
                let (i, to, how, level) = (r.n(d.marks.len()), r.n(300), r.n(4), d.takes_marks(k) && !matches!(k, Digital(_)));
                let under = crate::marks::Under { chan: k, mode: d.mark_mode(k), value: Some(7.0) };
                app.docs[di].mark_step(|m| match how {
                    0 => _ = m.remove(i),
                    1 => m[i].text = m[i].with_words(&format!("words {to}")),
                    2 if level => m[i].drag(4, to, Some(under)),
                    _ => m[i].drag(3, to, None),
                });
                format!("mark {i} changed: {how} {to}")
            }
            36 if o.nonsteps && !matches!(k, Digital(_)) && !matches!(k, Computed(j) if d.pending_digital(j)) => {
                nonstep = true;
                let (at, value) = (r.n(2), r.n(50) as f64);
                app.docs[di].hviz[at] = HVizir { shown: true, chan: Some(k), value };
                format!("visor {at} on {n}")
            }
            _ => continue,
        };
        app.dlg.alerts.clear();
        if without_channel(&app.docs[di]).is_some() { UNREAD.set(true) }
        log.push(what.clone());
        app.track_settings();
        if let Err(e) = sane(&mut app, di) { fail!("after the command: {e}") }
        let after = all(&app.docs[di]);
        let k2 = app.docs[di].undo.len();
        if nonstep && k2 != steps { fail!("a step of {what}") }
        if nonstep || what.starts_with("save") { continue }
        if k2 <= steps {
            let x = diff(&after, &before, false);
            if !x.is_empty() && !what.starts_with("load") && k2 == steps { fail!("CHANGED WITHOUT A STEP {}", x.join("\n")) }
            continue;
        }
        // Undone at once: as before.
        let m = k2 - steps;
        app.docs[di].set.modified = false;
        for _ in 0..m { if let Err(e) = step(&mut app, true) { fail!("{e}") } app.track_settings(); }
        if what != "merge" {
            let x = diff(&all(&app.docs[di]), &before, false);
            if !x.is_empty() { fail!("UNDO AT ONCE of {what}: {}", x.join("\n")) }
        }
        if let Err(e) = sane(&mut app, di) { fail!("undone at once: {e}") }
        for _ in 0..m { if let Err(e) = step(&mut app, false) { fail!("{e}") } app.track_settings(); }
        let x = diff(&all(&app.docs[di]), &after, false);
        if !x.is_empty() { fail!("REDO AT ONCE of {what}: {}", x.join("\n")) }
        if let Err(e) = sane(&mut app, di) { fail!("redone at once: {e}") }
        let x = diff(&all(&app.docs[1 - di]), &second, false);
        if !x.is_empty() { fail!("THE OTHER TAB {}", x.join("\n")) }
    }
    app.active = Some(0);
    app.track_settings();
    let end = all(&app.docs[0]);
    let end_len = app.docs[0].undo.len();
    let mut first: Option<Vec<String>> = None;
    log.push("TO THE END".into());
    for round in 0..2 {
        while let Some(s) = app.docs[0].undo.last() {
            let kd = kind(s);
            if let Err(e) = step(&mut app, true) { fail!("end: {e}") }
            if let Err(e) = sane(&mut app, 0) { fail!("end, undo {kd} to {}: {e}", app.docs[0].undo.len()) }
        }
        let now = all(&app.docs[0]);
        if !o.nonsteps && !touched {
            let x = diff(&now, &begin, o.merges || o.loads);
            if !x.is_empty() { fail!("BEGINNING round {round}: {}", x.join("\n")) }
        }
        if let Some(f) = &first {
            // (A visor moved since a step that took it off: the first way down has the one before, the second the other.)
            let [now, f] = [&now, f].map(|v| v.iter().filter(|l| !l.starts_with("hviz")).cloned().collect::<Vec<_>>());
            let x = diff(&now, &f, o.merges || o.loads);
            if !x.is_empty() { fail!("BEGINNING again: {}", x.join("\n")) }
        }
        first = Some(now);
        while app.docs[0].undo.len() < end_len {
            let Some(s) = app.docs[0].redo.last() else { fail!("no redo") };
            let kd = kind(s);
            if let Err(e) = step(&mut app, false) { fail!("end: {e}") }
            if let Err(e) = sane(&mut app, 0) { fail!("end, redo {kd}: {e}") }
        }
        let x = diff(&all(&app.docs[0]), &end, o.merges || o.loads);
        if !x.is_empty() { fail!("END round {round}: {}", x.join("\n")) }
    }
    Ok(())
}

/// The runs of one kind; the shortest of those that failed are told.
fn many(o: Opt) {
    let number = |n: &str| std::env::var(n).ok().and_then(|v| v.parse::<u64>().ok());
    let long = number("FV_HISTORY_RUNS");
    let seeds: Vec<u64> = number("FV_HISTORY_SEED").map_or_else(|| (0..long.unwrap_or(25)).collect(), |s| vec![s]);
    let parts = number("FV_HISTORY_PARTS").unwrap_or(1) as usize;
    let failed = std::sync::Mutex::new(Vec::new());
    std::thread::scope(|t| {
        for part in 0..parts {
            let (seeds, failed, o) = (&seeds, &failed, &o);
            t.spawn(move || {
                for &s in seeds.iter().skip(part).step_by(parts) {
                    let done = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run(s, o)));
                    let done = done.unwrap_or_else(|e| Err(format!("PANIC {:?}", e.downcast_ref::<String>().cloned().or(e.downcast_ref::<&str>().map(|s| s.to_string())))));
                    if let Err(e) = done {
                        failed.lock().unwrap().push((e.lines().count(), format!("seed {s}: {e}")));
                    }
                }
            });
        }
    });
    let mut failed = failed.into_inner().unwrap();
    failed.sort();
    let told: Vec<String> = failed.iter().take(6).map(|f| f.1.chars().take(5000).collect()).collect();
    assert!(failed.is_empty(), "{} of {} failed\n{}", failed.len(), seeds.len(), told.join("\n=======\n"));
}

const STEPS: Opt = Opt { merges: false, loads: false, saves: false, nonsteps: false, ops: 40 };

#[test]
fn steps_alone() {
    many(STEPS);
}

#[test]
fn steps_and_what_is_none() {
    many(Opt { nonsteps: true, ..STEPS });
}

#[test]
fn steps_and_merges() {
    many(Opt { merges: true, ops: 30, ..STEPS });
}

#[test]
fn merges_and_what_is_no_step() {
    many(Opt { merges: true, nonsteps: true, ops: 30, ..STEPS });
}

#[test]
fn settings_loads() {
    many(Opt { loads: true, nonsteps: true, ops: 30, ..STEPS });
}

#[test]
fn everything_with_saves() {
    many(Opt { merges: true, loads: true, saves: true, nonsteps: true, ops: 30 });
}
