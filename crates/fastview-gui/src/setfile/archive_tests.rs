//! The archive of a record («Архів осцилограми (.zip)», #649): unpacked elsewhere and opened, it looks as in the tab.

use super::delete_tests::{all_of, at};
use super::new_record_tests::{again, opened};
use crate::app::{App, ChanKey, Command, Doc, HVizir, ValueMode};
use crate::marks::{Mark, MarkKind};
use crate::diagram::ChanPair;
use crate::oscgeom::Window;
use crate::timeaxis::AxisZero;
use eframe::egui::{self, Color32};
use fvb_core::comtrade::{self, CffSections, Encoding};
use fvb_core::harmonic::{Harm, Norm};
use fvb_core::recset::{SetNode, SetTree};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The entries of a `.zip` of stored files, written into `dir`.
pub(super) fn unpack(zip: &[u8], dir: &Path) -> Vec<String> {
    let mut names = Vec::new();
    let mut at = 0;
    let word = |p: usize, n: usize| zip[p..p + n].iter().rev().fold(0usize, |v, &b| v << 8 | usize::from(b));
    while word(at, 4) == 0x0403_4b50 {
        let (size, name) = (word(at + 18, 4), word(at + 26, 2));
        let from = at + 30 + name + word(at + 28, 2);
        let name = String::from_utf8(zip[at + 30..at + 30 + name].to_vec()).unwrap();
        assert_eq!(word(at + 6, 2) & 0x800 != 0, !name.is_ascii(), "the name's encoding is said");
        std::fs::write(dir.join(&name), &zip[from..from + size]).unwrap();
        names.push(name);
        at = from + size;
    }
    names
}

/// The bytes of the archive that the command writes to `to`.
pub(super) fn archived(app: &mut App, to: &Path) -> Vec<u8> {
    let (_guard, answer) = crate::sysdlg::testing::gate();
    answer.send(Some((to.to_path_buf(), None))).unwrap();
    app.dispatch(Command::Archive);
    let ctx = egui::Context::default();
    for _ in crate::testkit::patience() {
        app.poll_sysdlg(&ctx);
        if !app.sysdlg_busy() {
            return std::fs::read(to).unwrap_or_else(|e| panic!("{e}: {:?}", app.dlg.alert()));
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    panic!("the dialog did not answer");
}

/// The files of a folder.
fn listing(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()).filter(|p| p.is_file()).map(|p| (p.file_name().unwrap().to_string_lossy().into_owned(), std::fs::read(&p).unwrap())).collect()
}

/// The tab, as text, with its settings and history.
fn tab(app: &App) -> String {
    let d = &app.docs[0];
    let mut t = d.set.tree.clone();
    d.store_settings(&mut t, false);
    let marks = (d.set.modified, d.undo.len(), d.redo.len(), d.pending.len(), &d.selection, d.main_cursor, d.v_shown, d.codepage, &d.name_raw, d.merge_offset);
    let sums: Vec<u64> = d.osc.analog.iter().map(|c| &c.samples).chain(d.computed.iter().map(|c| &c.samples)).map(|s| s.iter().fold(0u64, |h, v| h.rotate_left(5) ^ v.to_bits())).collect();
    format!("{}\n{marks:?}\n{sums:?}\n{:?}\n{}\n{}", all_of(app), d.rec_diff, t.to_xml(), d.set.tree.to_xml())
}

/// The archive of the document, unpacked and opened: nothing on the disk changes by it, nor in the tab.
fn through(app: &mut App, disk: &Path) -> (App, tempfile::TempDir, Vec<String>) {
    app.track_settings();
    let (files, was) = (listing(disk), tab(app));
    let out = tempfile::tempdir().unwrap();
    let zip = archived(app, &out.path().join("the.zip"));
    assert!(listing(disk) == files, "the disk");
    let (was, now): (Vec<_>, Vec<_>) = (was.lines().map(String::from).collect(), tab(app).lines().map(String::from).collect());
    for (a, b) in was.iter().zip(&now) {
        assert_eq!(a, b, "the tab");
    }
    assert_eq!(was.len(), now.len());
    app.track_settings();
    assert_eq!(tab(app).lines().count(), now.len());
    let to = out.path().join("unpacked");
    std::fs::create_dir(&to).unwrap();
    let names = unpack(&zip, &to);
    let record = names.iter().find(|n| n.ends_with(".cfg") || n.ends_with(".cff")).unwrap();
    (again(&to.join(record)), out, names)
}

fn ext(names: &[String]) -> Vec<&str> {
    names.iter().map(|n| n.rsplit_once('.').unwrap().1).collect()
}

/// The record as it is shown.
fn comment(d: &Doc) -> String {
    let typed = d.set.tree.section("Comments").and_then(|c| c.attrs.get("UserData")).cloned();
    typed.unwrap_or_else(|| d.hdr_text()).replace('\r', "")
}

/// How a channel looks: what is said of it but its values, and these.
fn looks(d: &Doc) -> BTreeMap<String, (String, Vec<f64>)> {
    let group = |k: ChanKey| {
        let g = d.group_of(k)?;
        let all = (0..d.osc.analog.len()).map(ChanKey::Analog).chain((0..d.computed.len()).map(ChanKey::Computed));
        let mut names: Vec<String> = all.filter(|k| d.group_of(*k) == Some(g)).map(|k| d.key_name(k)).collect();
        names.sort();
        Some(names)
    };
    let window = |w: Option<Window>, k: f64| w.map(|w| (format!("{:.3e} {:.3e}", w.lo * k, w.hi * k), w.kind));
    let mut out = BTreeMap::new();
    for (i, (a, v)) in d.osc.analog.iter().zip(&d.chans).enumerate() {
        let text = format!(
            "{:?} {:?} {:?} {:?} {:?} {:?} {:?} {:?} {:?} {:?}",
            (v.visible, v.invert, v.remove_dc), v.mode, v.color, v.height, v.name_color, v.name_style, window(v.window, 1.0), v.stats, (v.on_freq, v.on_vector, v.on_circle), group(ChanKey::Analog(i))
        );
        out.insert(a.id.clone(), (text, a.samples.to_vec()));
    }
    for (j, v) in d.computed.iter().enumerate() {
        let m = fvb_core::units::normalize(v.unit.trim()).mult;
        let text = format!(
            "{:?} {:?} {:?} {:?} {:?} {:?} {:?} {:?} {:?} {:?}",
            (v.visible, v.invert, v.remove_dc), v.mode, v.color, v.height, v.name_color, v.name_style, window(v.window, 1.0), v.stats, (v.on_freq, v.on_vector, v.on_circle), group(ChanKey::Computed(j))
        );
        out.insert(v.name.clone(), (text, v.raw.iter().map(|x| x * m).collect()));
    }
    for (i, c) in d.osc.digital.iter().enumerate() {
        let f = d.dig(i);
        out.insert(c.id.clone(), (format!("{} {:?}", d.digital_visible[i], (f.invert, f.remove_dc, f.mode, f.color, f.name_color, f.name_style)), c.samples.iter().map(|b| f64::from(u8::from(*b))).collect()));
    }
    out
}

fn peak(v: &[f64]) -> f64 {
    v.iter().filter(|v| v.is_finite()).fold(0.0, |m, v| m.max(v.abs()))
}

/// The values `b` are `a` within `off`; what is no number in `a` may be anything. `or`: a second value each may have.
fn same_values(a: &[f64], b: &[f64], off: f64, or: &[f64]) -> Result<(), String> {
    if a.len() != b.len() {
        return Err(format!("{} and {} samples", a.len(), b.len()));
    }
    let far = |x: f64, y: f64| (x - y).abs() > off + 1e-9;
    match (0..a.len()).position(|k| a[k].is_finite() && far(a[k], b[k]) && or.get(k).is_none_or(|w| far(*w, b[k]))) {
        Some(k) => Err(format!("{} for {} at {k}, {off} allowed", b[k], a[k])),
        None => Ok(()),
    }
}

/// What the archive of `app` shows when it is opened elsewhere, `b`, is what `app` shows. `merged`: how far a value may be, of
/// the largest one, where channels of two records came together.
fn check(app: &App, b: &App, merged: Option<f64>, tag: &str) {
    let (d, e) = (&app.docs[0], &b.docs[0]);
    assert!(e.open_alerts.is_empty() && b.dlg.alert().is_none(), "{tag}: {:?} {:?}", e.open_alerts, b.dlg.alert());
    assert!(!e.set.modified, "{tag}");
    assert_eq!((&d.osc.station, &d.osc.device), (&e.osc.station, &e.osc.device), "{tag}");
    // (A new record may have its names in 1251, for one that 866 has not.)
    assert!(d.codepage == e.codepage || merged.is_some(), "{tag}: {:?}", e.codepage);
    assert_eq!(d.osc.file_type(), e.osc.file_type(), "{tag}: the record's own type");
    assert_eq!(comment(d), comment(e), "{tag}: the comment");
    let (was, now) = (looks(d), looks(e));
    assert_eq!(was.keys().collect::<Vec<_>>(), now.keys().collect::<Vec<_>>(), "{tag}");
    // The samples at which a channel of the record has another value in the file; a formula over it has another one there.
    let other = d.osc.analog.iter().filter_map(|c| Some((c, &now.get(&c.id)?.1))).fold(vec![false; d.osc.time.len()], |mut o, (c, v)| {
        let off = merged.unwrap_or(0.0) * peak(&c.samples) + 1e-9;
        o.iter_mut().zip(c.samples.iter().zip(v)).for_each(|(o, (x, y))| *o |= (x - y).abs() > off);
        o
    });
    for (name, (look, values)) in &was {
        let (l, v) = &now[name];
        assert_eq!(look, l, "{tag}: {name}");
        // (A resampled value goes to a step of its file, and the time added to a record has the nearest one to 0 there is.)
        let of = |d: &Doc| d.osc.analog.iter().position(|c| c.id == *name).filter(|_| merged.is_some());
        let or = of(d).map(|i| comtrade::as_written(&d.osc, &d.osc.analog[i])).unwrap_or_default();
        let step = of(e).map_or(0.0, |i| e.osc.analog[i].step().abs());
        let formula = merged.is_some() && d.computed.iter().any(|c| c.name == *name);
        // (A formula over a channel without its DC part has small values of large ones.)
        let whole = d.osc.analog.iter().zip(&d.chans).filter(|(_, v)| formula && v.remove_dc).map(|(c, _)| peak(&c.samples)).fold(0.0, f64::max);
        let off = merged.unwrap_or(0.0) * peak(values).max(whole) + step / 2.0;
        // (And where such a channel has other values in time that is added, another DC part is taken off all of it.)
        let all = whole > 0.0 && other.contains(&true);
        let values: Vec<f64> = values.iter().zip(&other).map(|(x, o)| if formula && (*o || all) { f64::NAN } else { *x }).collect();
        same_values(&values, v, off, &or).unwrap_or_else(|e| panic!("{tag}: {name}: {e}"));
    }
    let lanes = |d: &Doc| crate::lanes::lane_layout(d).iter().filter(|r| r.key.is_channel()).map(|r| d.key_name(r.key)).collect::<Vec<_>>();
    assert_eq!(lanes(d), lanes(e), "{tag}: the order");
    let formulas = |d: &Doc| d.computed.iter().filter(|c| !c.kept).map(|c| (c.name.clone(), c.formula.clone())).collect::<Vec<_>>();
    assert_eq!(formulas(d), formulas(e), "{tag}: the formulas");
    let sorted = |v: Vec<String>| { let mut v = v; v.sort(); v };
    // (A channel made of a formula one that is gone has its unit without the prefix.)
    let times = |d: &Doc, k: ChanKey| if let ChanKey::Computed(j) = k { fvb_core::units::normalize(d.computed[j].unit.trim()).mult } else { 1.0 };
    let marks = |d: &Doc| {
        let one = |c: &Mark| {
            let mut c = c.clone();
            if let MarkKind::Level { chan, value, .. } = &mut c.kind {
                *value *= times(d, *chan);
            }
            let on: Vec<String> = c.chans().map(|k| d.key_name(k)).collect();
            // (A formula channel that is gone is a channel of the record there.)
            c.chans_mut().for_each(|k| *k = ChanKey::Analog(0));
            format!("{on:?} {:?} {:?} {:?} {:?}", c.kind, c.text, c.locked, c.hidden)
        };
        sorted(d.marks.iter().map(one).collect())
    };
    assert_eq!(marks(d), marks(e), "{tag}: the marks");
    assert_eq!((&d.rx_pairs, &d.dif_pairs), (&e.rx_pairs, &e.dif_pairs), "{tag}: the pairs");
    assert_eq!((d.main_cursor, d.aux_cursor, d.v3_cursor, d.v_shown, d.diff_band), (e.main_cursor, e.aux_cursor, e.v3_cursor, e.v_shown, e.diff_band), "{tag}: the visors");
    let levels = |d: &Doc| d.hviz.map(|h| h.chan.map(|k| (d.key_name(k), format!("{:.4e}", h.value * times(d, k)), h.shown)));
    assert_eq!(levels(d), levels(e), "{tag}");
    let axes = |d: &Doc| d.axes.iter().map(|a| (a.name.clone(), a.unit, a.zero, a.visible)).collect::<Vec<_>>();
    assert_eq!(axes(d), axes(e), "{tag}");
    assert_eq!((d.y_analog, d.time_unit, d.show_grid), (e.y_analog, e.time_unit, e.show_grid), "{tag}");
    let corrected = |d: &Doc| fvb_core::freqcorr::candidate_names(&d.osc).get((d.osc.freq_sel as usize).wrapping_sub(1)).cloned();
    assert_eq!(corrected(d), corrected(e), "{tag}: the correction");
    // The diagrams' settings; of a record that is its file, all the settings.
    let plain = |d: &Doc| {
        let mut t = d.set.tree.clone();
        d.store_settings(&mut t, false);
        // (The code page is compared by itself: of a record in KOI8-R the archive has to say it.)
        for attr in ["SavedFor", "CodepageEnc"] {
            t.section_mut("Oscillogram").attrs.remove(attr);
        }
        // (The comments are compared by themselves: an open turns the order of the marks round.)
        t.sections.remove("Comments");
        // (Each element gets its name among its attributes when it is read.)
        fn bare(n: &mut SetNode) {
            // (A colour by the place may be one of its own there; the colours are compared by themselves.)
            for a in ["name", "CustomColorSet", "colorCustom"] {
                n.attrs.remove(a);
            }
            n.children.values_mut().for_each(bare);
        }
        t.sections.values_mut().for_each(bare);
        t
    };
    let (mut a, mut b) = (plain(d), plain(e));
    if merged.is_some() || d.unlike_file().any() {
        let charts = |t: &mut SetTree| t.sections.retain(|k, _| ["Circle Chart", "Diff Chart", "Vector Chart", "Frequency Chart"].contains(&k.as_str()) || crate::quick_ui::PAGE_KEYS.contains(&k.as_str()));
        charts(&mut a);
        charts(&mut b);
    }
    for (k, s) in &a.sections {
        assert_eq!(Some(s), b.section(k), "{tag}: {k}");
    }
    assert_eq!(a.sections.len(), b.sections.len(), "{tag}");
}

/// Everything there is to set on the record of [`opened`], without saving it.
fn dress(app: &mut App) {
    app.append_computed(&[("Kv".into(), "Ua*3[kV]".into()), ("Sum".into(), "Ua+Kv".into())]).unwrap();
    app.docs[0].type_record_comment("Коментар і ґанок\nдругий рядок");
    let d = &mut app.docs[0];
    (d.chans[0].invert, d.chans[0].visible, d.chans[1].mode, d.chans[1].height) = (true, false, ValueMode::Rms, Some(1.5));
    (d.chans[1].color, d.chans[1].custom_color) = (Color32::from_rgb(1, 2, 3), true);
    d.chans[1].window = Some(Window { lo: -5.0, hi: 7.0, kind: 0 });
    d.computed[1].invert = true;
    d.dig_mut(1).invert = true;
    let (ia, kv) = (at(d, "Ia"), at(d, "Kv"));
    d.marks.push(Mark::level(kv, 1.25, 10, 90).said("рівень"));
    d.marks.push(Mark::moment_at(ChanKey::Analog(0), 33).said("moment"));
    d.hviz[0] = HVizir { shown: true, chan: Some(ia), value: -0.5 };
    (d.main_cursor, d.v_shown[0], d.v1_placed) = (123, true, true);
    d.rx_pairs = vec![ChanPair { a: "Ua".into(), b: "Ia".into(), on: true }];
    d.dif_pairs = vec![ChanPair { a: "Ia".into(), b: "Kv".into(), on: false }];
    d.add_axis("вісь", crate::app::TimeUnit::Milli, AxisZero::Trigger, false);
    d.set.tree.section_mut("Circle Chart").child_mut("Selected Block").set_str("name2", "x");
    d.set.tree.section_mut("PhaseResistPage").set_str("R0", "2.5");
    assert!(d.move_lanes(&[ia], 2));
    d.recompute_signals();
    d.set.modified = true;
}

/// A record with unsaved settings: its files go in as they are on the disk, with what Save would write, and the typed comment.
/// Each revision and data-file type, as two files and as one.
#[test]
fn the_archive_opens_as_the_tab_looks() {
    let types = [("ASCII", 1991), ("BINARY", 1991), ("ASCII", 1999), ("BINARY", 1999), ("ASCII", 2013), ("BINARY", 2013), ("BINARY32", 2013), ("FLOAT32", 2013)];
    for (format, rev) in types {
        for cff in [false, true] {
            if cff && rev != 2013 {
                continue;
            }
            let tag = format!("{format} {rev} {cff}");
            let dir = tempfile::tempdir().unwrap();
            let mut app = opened(dir.path(), format, rev);
            std::fs::write(dir.path().join("rec.hdr"), "its own comment").unwrap();
            if cff {
                std::fs::remove_file(dir.path().join("rec.hdr")).unwrap();
                let sections = CffSections { hdr: Some("its own comment\r\n".into()), inf: Some("inf\r\n".into()), ..Default::default() };
                let bytes = comtrade::write_cff(&app.docs[0].osc, &sections, Encoding::Cp1251).unwrap();
                std::fs::write(dir.path().join("rec.cff"), bytes).unwrap();
                for e in ["cfg", "dat"] {
                    std::fs::remove_file(dir.path().join("rec").with_extension(e)).unwrap();
                }
            }
            let rec = dir.path().join(if cff { "rec.cff" } else { "rec.cfg" });
            app = again(&rec);
            // Nothing set: the very files.
            let (b, out, names) = through(&mut app, dir.path());
            assert_eq!(ext(&names), if cff { &["cff", "set", "csv"][..] } else { &["cfg", "dat", "hdr", "set", "csv"] }, "{tag}");
            for (name, bytes) in listing(dir.path()) {
                assert!(std::fs::read(out.path().join("unpacked").join(&name)).unwrap() == bytes, "{tag}: {name}");
            }
            check(&app, &b, None, &tag);

            dress(&mut app);
            let (b, out, _) = through(&mut app, dir.path());
            check(&app, &b, None, &tag);
            assert!(app.docs[0].set.modified && !dir.path().join("rec.set").exists(), "{tag}: not saved by it");
            let unpacked = out.path().join("unpacked");
            if cff {
                let (_, s) = comtrade::parse_cff(&std::fs::read(unpacked.join("rec.cff")).unwrap(), Encoding::Cp1251).unwrap();
                assert_eq!((s.hdr.as_deref(), s.inf.as_deref()), (Some("Коментар і ґанок\r\nдругий рядок\r\n"), Some("inf\r\n")), "{tag}");
            } else {
                let hdr = std::fs::read(unpacked.join("rec.hdr")).unwrap();
                assert_eq!(comtrade::decode_bytes(&hdr, Encoding::Cp1251), "Коментар і ґанок\r\nдругий рядок", "{tag}");
                for e in ["cfg", "dat"] {
                    assert!(std::fs::read(unpacked.join("rec").with_extension(e)).unwrap() == std::fs::read(rec.with_extension(e)).unwrap(), "{tag}: {e}");
                }
            }
            // Its `.set` is its own beside a record of the other type.
            let mut t = SetTree::default();
            assert!(t.load_path(&unpacked.join("rec.set")));
            assert_eq!(t.section("Oscillogram").unwrap().get_str("SavedFor", ""), if cff { "rec.cff" } else { "rec.cfg" }, "{tag}");
        }
    }
}

/// Pasted, merged and deleted channels: the archive has the new record in the record's own type, its computed channels still
/// formulas; the tab keeps its paste.
#[test]
fn the_archive_of_a_changed_record_is_the_new_one() {
    for (format, rev) in [("ASCII", 1991), ("BINARY", 1999), ("FLOAT32", 2013)] {
        for what in ["pasted", "merged", "deleted", "kept"] {
            let tag = format!("{format} {rev} {what}");
            let dir = tempfile::tempdir().unwrap();
            let mut app = opened(dir.path(), format, rev);
            dress(&mut app);
            match what {
                "deleted" => app.delete_channels(0, &[ChanKey::Analog(2), ChanKey::Digital(0)], false),
                // (Its formulas' channels keep their values.)
                "kept" => app.delete_channels(0, &[at(&app.docs[0], "Ia")], false),
                _ => {
                    app.docs[0].selection = [ChanKey::Analog(0), ChanKey::Digital(0)].into();
                    app.copy_channels_for_merge();
                    app.docs[0].selection = [ChanKey::Analog(1)].into();
                    app.paste_channels_for_merge();
                    assert!(!app.docs[0].pending.is_empty());
                }
            }
            if what == "merged" {
                app.merge_records();
            }
            assert!(app.docs[0].unlike_file().any(), "{tag}");
            let (b, _out, _) = through(&mut app, dir.path());
            assert_eq!(app.docs[0].pending.is_empty(), what != "pasted", "{tag}");
            // (The paste is compared as merged.)
            if what == "pasted" {
                app.merge_records();
            }
            check(&app, &b, Some(1e-4), &tag);
            assert!(b.docs[0].computed.iter().any(|c| c.name == "Sum"), "{tag}: a formula still");
            assert!(app.dlg.alert().is_none(), "{tag}: nothing lost: {:?}", app.dlg.alert());
        }
    }
}

/// A channel with a magnitude and an angle, of the record by a save before or by its formula, has its angle in the archive, of
/// the record as it is and after a paste.
#[test]
fn an_impedance_has_its_angle_in_the_archive() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = opened(dir.path(), "FLOAT32", 2013);
    app.append_computed(&[("Z".into(), "Mod:(Ua/Ia)[Ohm]".into())]).unwrap();
    app.save_doc_to(0, &dir.path().join("z.cfg")).unwrap();
    app.append_computed(&[("Zf".into(), "Mod:(Ua/Ia)[Ohm]".into())]).unwrap();
    let angles = |app: &App| {
        let d = &app.docs[0];
        let own = d.osc.analog.iter().find(|c| c.id == "Z").and_then(|c| c.known_phasors()).expect("the angle of the channel").to_vec();
        (own[200], d.computed.iter().find(|c| c.name == "Zf").and_then(|c| c.raw_phasors.as_ref()).expect("the angle of the formula")[200])
    };
    let was = angles(&app);
    assert!(was.0.im.abs() > 1e-3 && (was.0 - was.1).norm() < 1e-3 * was.0.norm(), "{was:?}");
    for paste in [false, true] {
        if paste {
            app.docs[0].selection = [ChanKey::Analog(2)].into();
            app.copy_channels_for_merge();
            app.paste_channels_for_merge();
        }
        let (b, _out, _) = through(&mut app, dir.path());
        let now = angles(&b);
        assert!((now.0 - was.0).norm() + (now.1 - was.1).norm() < 1e-5 * was.0.norm(), "pasted {paste}: {now:?} for {was:?}");
        assert!(app.dlg.alert().is_none(), "{:?}", app.dlg.alert());
    }
}

/// A pasted channel whose name has a comma, as a rename may give, does not break the line of the `.cfg`: in the archive and in
/// a new record.
#[test]
fn a_comma_in_a_pasted_name_ends_no_field() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = opened(dir.path(), "BINARY", 1999);
    crate::chandlg::rename(&mut app.docs[0], ChanKey::Analog(1), "Струм, фаза і").unwrap();
    app.docs[0].selection = [ChanKey::Analog(1)].into();
    app.copy_channels_for_merge();
    app.paste_channels_for_merge();
    let (b, _out, _) = through(&mut app, dir.path());
    let to = dir.path().join("out.cfg");
    app.save_doc_to(0, &to).unwrap();
    check(&app, &b, Some(0.0), "archived");
    check(&app, &again(&to), None, "saved as");
    assert_eq!(app.docs[0].osc.analog.iter().filter(|c| c.id.contains("Струм, фаза і") && c.unit == "A").count(), 2);
}

/// Blanks at the ends of a pasted name, as a rename may give them, are not read back from a `.cfg`: the settings have them.
#[test]
fn blanks_around_a_pasted_name_stay() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = opened(dir.path(), "BINARY", 1999);
    app.docs[0].osc.analog[0].id = " Uab".into();
    app.docs[0].mark_alias(ChanKey::Analog(0), true);
    app.docs[0].selection = [ChanKey::Analog(0)].into();
    app.copy_channels_for_merge();
    app.paste_channels_for_merge();
    let pasted = app.docs[0].pending[0].name().to_string();
    assert!(pasted.starts_with(' '), "{pasted:?}");
    app.docs[0].chans[0].invert = true;
    app.docs[0].recompute_signals();
    let (b, _out, _) = through(&mut app, dir.path());
    let to = dir.path().join("out.cfg");
    app.save_doc_to(0, &to).unwrap();
    check(&app, &b, Some(0.0), "archived");
    check(&app, &again(&to), None, "saved as");
    assert!(app.docs[0].osc.analog.iter().any(|c| c.id == pasted));
}

/// The archive that is there stays when the new one cannot be written, and a box says so.
#[test]
fn a_failed_archive_leaves_the_old_one() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = opened(dir.path(), "BINARY", 1999);
    let out = tempfile::tempdir().unwrap();
    let zip = out.path().join("the.zip");
    std::fs::write(&zip, "the old one").unwrap();
    crate::recfiles::FULL_AFTER.set(Some(1000));
    let there = archived(&mut app, &zip);
    crate::recfiles::FULL_AFTER.set(None);
    assert_eq!(there, b"the old one");
    assert!(app.dlg.alert().is_some_and(|t| t.contains("the.zip")), "{:?}", app.dlg.alert());
    assert_eq!(listing(out.path()).len(), 1, "nothing beside it");
    app.dlg.alerts.clear();
    assert!(archived(&mut app, &zip).starts_with(b"PK") && app.dlg.alert().is_none());
}

/// The command «Архів осцилограми (.zip)» with each of `answers` given to the next dialog or question, until nothing more is asked.
fn archive_answering(app: &mut App, answers: &[Option<&Path>]) {
    let (_guard, answer) = crate::sysdlg::testing::gate();
    answer.send(answers[0].map(|p| (p.to_path_buf(), None))).unwrap();
    app.dispatch(Command::Archive);
    let ctx = egui::Context::default();
    let mut left = answers[1..].iter();
    for a in left.by_ref() {
        // (The next one is asked for while this one's answer is taken.)
        crate::sysdlg::testing::next().send(a.map(|p| (p.to_path_buf(), None))).unwrap();
        answered(app, &ctx, true);
    }
    answered(app, &ctx, false);
}

/// The dialog under way has its answer; `more`: and another one is asked for.
fn answered(app: &mut App, ctx: &egui::Context, more: bool) {
    for _ in crate::testkit::patience() {
        app.poll_sysdlg(ctx);
        let waits = crate::sysdlg::testing::ANSWER.lock().unwrap().is_some();
        if if more { !waits } else { !app.sysdlg_busy() } {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    panic!("the dialog did not answer");
}

/// #689: an archive goes into a `.zip` only, whatever name the dialog gives: never in the place of the record's own file, nor of an
/// archive that the dialog has not asked about.
#[test]
fn an_archive_is_a_zip_and_never_a_records_file() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = opened(dir.path(), "BINARY", 1999);
    let was = listing(dir.path());
    for name in ["rec.cfg", "rec.dat", "rec"] {
        let (to, zip) = (dir.path().join(name), dir.path().join(format!("{name}.zip")));
        archive_answering(&mut app, &[Some(&to)]);
        let mut now = listing(dir.path());
        let made = now.remove(&format!("{name}.zip")).unwrap_or_else(|| panic!("no archive for {name}"));
        assert!(made.starts_with(b"PK") && app.status.contains(&format!("{name}.zip")), "{}", app.status);
        assert!(now == was, "{name}: nothing else is written");
        // One that is there is asked about: no goes back to the dialog, where nothing is chosen then.
        std::fs::write(&zip, "the old one").unwrap();
        archive_answering(&mut app, &[Some(&to), None, None]);
        assert_eq!(std::fs::read(&zip).unwrap(), b"the old one");
        archive_answering(&mut app, &[Some(&to), Some(&to)]);
        assert!(std::fs::read(&zip).unwrap().starts_with(b"PK"));
        std::fs::remove_file(&zip).unwrap();
    }
    // (By any spelling.)
    let zip = dir.path().join("rec.ZIP");
    archive_answering(&mut app, &[Some(&zip)]);
    assert!(listing(dir.path()).contains_key("rec.ZIP"));
}

/// #689: after an archive that failed the status line does not tell of the one before.
#[test]
fn a_failed_archive_is_not_told_as_saved() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = opened(dir.path(), "BINARY", 1999);
    let out = tempfile::tempdir().unwrap();
    let zip = out.path().join("the.zip");
    archived(&mut app, &zip);
    assert!(app.status.contains("the.zip"));
    crate::recfiles::FULL_AFTER.set(Some(1000));
    archived(&mut app, &zip);
    crate::recfiles::FULL_AFTER.set(None);
    assert_eq!((app.status.as_str(), app.dlg.alerts.len()), ("", 1));
    archived(&mut app, &zip);
    crate::util::MOST_ZIP.set(Some(10));
    archived(&mut app, &zip);
    crate::util::MOST_ZIP.set(None);
    assert_eq!((app.status.as_str(), app.dlg.alerts.len()), ("", 2));
}

/// An archive of more bytes than a `.zip` can count is refused before anything is written.
#[test]
fn an_archive_too_large_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = opened(dir.path(), "BINARY", 1999);
    let out = tempfile::tempdir().unwrap();
    let zip = out.path().join("the.zip");
    let whole = archived(&mut app, &zip).len() as u64;
    for (most, refused) in [(whole, false), (whole - 1, true)] {
        std::fs::write(&zip, "the old one").unwrap();
        crate::util::MOST_ZIP.set(Some(most));
        let there = archived(&mut app, &zip);
        crate::util::MOST_ZIP.set(None);
        assert_eq!(there == b"the old one", refused, "{most} of {whole}");
        assert_eq!(app.dlg.alerts.len(), usize::from(refused));
    }
}

/// The comment of a written `.cff` has its line to itself in every section, and is read back as typed without the settings.
#[test]
fn a_comment_in_a_cff_ends_its_line() {
    for typed in ["a note", "one\ntwo", "Нотатка і", "a line\n"] {
        let dir = tempfile::tempdir().unwrap();
        let mut app = opened(dir.path(), "FLOAT32", 2013);
        app.docs[0].type_record_comment(typed);
        app.append_computed(&[("K".into(), "Ua*2".into())]).unwrap();
        let out = dir.path().join("out.cff");
        app.save_doc_to(0, &out).unwrap();
        // (And once more, as it was read.)
        again(&out).save_doc_to(0, &dir.path().join("two.cff")).unwrap();
        for file in ["out", "two"] {
            let bytes = std::fs::read(dir.path().join(file).with_extension("cff")).unwrap();
            let want = [b"--- file type: HDR ---\r\n".to_vec(), comtrade::encode_text(&typed.replace('\n', "\r\n"), Encoding::Cp1251), b"\r\n--- file type: DAT".to_vec()].concat();
            assert!(bytes.windows(want.len()).any(|w| w == want), "{typed:?}: {file}");
            std::fs::remove_file(dir.path().join(file).with_extension("set")).unwrap();
            assert_eq!(comment(&again(&dir.path().join(file).with_extension("cff")).docs[0]), typed, "{file}");
        }
    }
}

/// What the archive cannot hold is said after it is written, in one box: the angle of a channel without its formula.
#[test]
fn what_the_archive_loses_is_said_after_it() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = opened(dir.path(), "BINARY", 1999);
    app.append_computed(&[("Z".into(), "Ua/Ia".into()), ("Z2".into(), "Z*2".into())]).unwrap();
    let _ = through(&mut app, dir.path());
    assert!(app.dlg.alert().is_none(), "the formulas are in it");
    app.delete_channels(0, &[ChanKey::Analog(1)], false);
    assert!(app.docs[0].computed[0].kept);
    app.append_computed(&[("Z3".into(), "Z*3".into())]).unwrap();
    let (b, _out, _) = through(&mut app, dir.path());
    assert_eq!(app.dlg.alerts.len(), 1);
    let text = app.dlg.alert().unwrap().to_string();
    assert!(text.contains("Z, Z2, Z3"), "{text}");
    assert!(app.setfile.window.is_none());
    assert!(b.docs[0].osc.analog.iter().any(|c| c.id == "Z") && b.docs[0].computed[0].name == "Z3");
}

/// A record gone from the disk, or written over by another one there, is packed as the tab has it.
#[test]
fn the_archive_has_the_tabs_record_whatever_the_disk_has() {
    for (format, rev) in [("ASCII", 1999), ("FLOAT32", 2013)] {
        for gone in [true, false] {
            let tag = format!("{format} {rev} {gone}");
            let dir = tempfile::tempdir().unwrap();
            let mut app = opened(dir.path(), format, rev);
            crate::chandlg::rename(&mut app.docs[0], ChanKey::Analog(0), "Напруга фази і").unwrap();
            app.docs[0].chans[0].invert = true;
            app.docs[0].recompute_signals();
            for e in ["cfg", "dat"] {
                let p = dir.path().join("rec").with_extension(e);
                if gone {
                    std::fs::remove_file(&p).unwrap();
                } else if e == "dat" {
                    let mut b = std::fs::read(&p).unwrap();
                    let n = b.len();
                    // A digit of a sample, or a low bit of one.
                    if format == "ASCII" { b[n - 20] = b'7' } else { b[n - 8] ^= 0x10 }
                    std::fs::write(&p, b).unwrap();
                }
            }
            let (b, _out, _) = through(&mut app, dir.path());
            check(&app, &b, None, &tag);
        }
    }
}

/// So it is with a file whose channel has been given another skew since, which counts for its angle (#467).
#[test]
fn the_archive_has_the_tabs_skews_whatever_the_disk_has() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = opened(dir.path(), "BINARY", 1999);
    let rec = dir.path().join("rec.cfg");
    let text = std::fs::read_to_string(&rec).unwrap();
    let other = text.replace("V,0.01,0.5,0,", "V,0.01,0.5,70,");
    assert_ne!(other, text);
    std::fs::write(&rec, other).unwrap();
    let (b, _out, _) = through(&mut app, dir.path());
    assert_eq!((b.docs[0].osc.analog[0].skew, b.docs[0].osc.counted_skew_us(0)), (0.0, 0.0));
    check(&app, &b, None, "another skew");
}

/// A record read in KOI8-R, which no file says and no guess finds, opens in the archive with its names, its comment and its
/// channels' settings where the program reads 1251.
#[test]
fn the_archive_of_a_koi8_record_opens_elsewhere() {
    let dir = tempfile::tempdir().unwrap();
    drop(opened(dir.path(), "BINARY", 1999));
    let rec = dir.path().join("rec.cfg");
    let text = String::from_utf8(std::fs::read(&rec).unwrap()).unwrap().replace("1,Ua,", "1,Напруга А,").replace("2,Ia,", "2,ТОК,");
    std::fs::write(&rec, comtrade::encode_text(&text, Encoding::Koi8r)).unwrap();
    std::fs::write(dir.path().join("rec.hdr"), comtrade::encode_text("Коментар", Encoding::Koi8r)).unwrap();
    let mut app = super::own_set_tests::new_app();
    app.encoding = Encoding::Koi8r;
    super::own_set_tests::open(&mut app, &rec);
    assert_eq!((app.docs[0].osc.analog[1].id.as_str(), app.docs[0].hdr_text().as_str()), ("ТОК", "Коментар"));
    app.docs[0].chans[0].invert = true;
    app.docs[0].chans[1].height = Some(2.0);
    app.append_computed(&[("K".into(), "ТОК*2".into())]).unwrap();
    let (b, out, names) = through(&mut app, dir.path());
    let mut same = super::own_set_tests::new_app();
    same.encoding = Encoding::Koi8r;
    super::own_set_tests::open(&mut same, &out.path().join("unpacked").join(names.iter().find(|n| n.ends_with(".cfg")).unwrap()));
    for (b, tag) in [(&b, "1251"), (&same, "KOI8-R")] {
        let d = &b.docs[0];
        assert_eq!((d.osc.analog[0].id.as_str(), d.osc.analog[1].id.as_str()), ("Напруга А", "ТОК"), "{tag}");
        assert_eq!((d.hdr_text().as_str(), d.chans[0].invert, d.chans[1].height), ("Коментар", true, Some(2.0)), "{tag}");
        assert_eq!(d.computed.len(), 1, "{tag}: {:?}", d.open_alerts);
    }
}

/// The names of a record in 1251 that is taken for an 866 one go into the archive byte for byte, also when the record has gone
/// from the disk; a renamed channel too. The settings are found by them (#667).
#[test]
fn the_archive_has_the_bytes_of_names_that_the_page_has_not() {
    for (gone, renamed) in [(false, false), (true, false), (true, true)] {
        let tag = format!("gone {gone}, renamed {renamed}");
        let dir = tempfile::tempdir().unwrap();
        let rec = super::beside_tests::record_of(dir.path(), ["Sі", "Uі", "Iє", "D1"], Encoding::Cp1251);
        let mut app = again(&rec);
        assert_eq!((app.docs[0].codepage, app.docs[0].osc.analog[0].id.as_str()), (Encoding::Cp866, "U¦"));
        if renamed {
            crate::chandlg::rename(&mut app.docs[0], ChanKey::Analog(0), "Напруга").unwrap();
        }
        app.docs[0].chans[0].invert = true;
        app.docs[0].chans[1].height = Some(2.0);
        app.docs[0].recompute_signals();
        let was = std::fs::read(&rec).unwrap();
        if gone {
            for e in ["cfg", "dat"] {
                std::fs::remove_file(rec.with_extension(e)).unwrap();
            }
        }
        let (b, out, _) = through(&mut app, dir.path());
        check(&app, &b, None, &tag);
        let cfg = std::fs::read(out.path().join("unpacked/rec.cfg")).unwrap();
        let names = |b: &[u8]| b.split(|c| *c == b'\n').take(7).map(|l| l.splitn(3, |c| *c == b',').take(2).map(<[u8]>::to_vec).collect::<Vec<_>>()).collect::<Vec<_>>();
        assert_eq!(names(&cfg), names(&was), "{tag}");
    }
}

/// Random chains over every revision and data-file type: what is done to a record, saved or not, and its archive opened
/// elsewhere.
#[test]
fn random_chains_and_their_archives() {
    let seeds: u64 = std::env::var("CASTOR_SEEDS").ok().and_then(|n| n.parse().ok()).unwrap_or(24);
    let first: u64 = std::env::var("CASTOR_FIRST").ok().and_then(|n| n.parse().ok()).unwrap_or(0);
    let mut done: BTreeMap<&str, usize> = BTreeMap::new();
    let failed: Vec<u64> = (first..first + seeds).filter(|&seed| std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| chain(seed, &mut done))).is_err()).collect();
    println!("{done:?}");
    assert!(failed.is_empty(), "{} chains of {seeds}: {failed:?}", failed.len());
}

/// The record in `path` opened by a program that reads KOI8-R where nothing says another encoding, when it is in that.
fn read_in(path: &Path, page: Encoding) -> App {
    let mut app = super::own_set_tests::new_app();
    if page == Encoding::Koi8r {
        app.encoding = page;
    }
    super::own_set_tests::open(&mut app, path);
    app
}

fn chain(seed: u64, done: &mut BTreeMap<&'static str, usize>) {
    let types = [("ASCII", 1991), ("BINARY", 1991), ("ASCII", 1999), ("BINARY", 1999), ("ASCII", 2013), ("BINARY", 2013), ("BINARY32", 2013), ("FLOAT32", 2013)];
    let mut s = (seed + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0x1357_9BDF_2468_ACE0;
    let mut random = |n: usize| {
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        (s % n as u64) as usize
    };
    let dir = tempfile::tempdir().unwrap();
    let (format, rev) = types[random(types.len())];
    drop(opened(dir.path(), format, rev));
    let mut rec: PathBuf = dir.path().join("rec.cfg");
    // The names of the file, in a code page.
    let page = [Encoding::Cp1251, Encoding::Cp866, Encoding::Koi8r, Encoding::Utf8][random(if rev == 2013 { 4 } else { 3 })];
    // (The last two are in 1251 and read as 866, which has no letter for some of their bytes, #667.)
    let koi8 = page == Encoding::Koi8r;
    let name = ["Ua", "Напруга фази А", "Фаза", "Ток А", "Uі", "Iєі"][random(if koi8 { 4 } else { 6 })];
    let text = String::from_utf8(std::fs::read(&rec).unwrap()).unwrap().replace("1,Ua,", &format!("1,{name},"));
    std::fs::write(&rec, comtrade::encode_text(&text, page)).unwrap();
    if random(2) == 0 {
        std::fs::write(rec.with_extension("hdr"), comtrade::encode_text("Запис реле захисту", if koi8 { page } else { Encoding::Cp1251 })).unwrap();
    }
    if rev == 2013 && random(2) == 0 {
        let bytes = comtrade::write_cff(&read_in(&rec, page).docs[0].osc, &CffSections { hdr: [None, Some("Нотатка\r\n".to_string())][random(2)].clone(), ..Default::default() }, page).unwrap();
        for e in ["cfg", "dat"] {
            std::fs::remove_file(rec.with_extension(e)).unwrap();
        }
        rec = rec.with_extension("cff");
        std::fs::write(&rec, bytes).unwrap();
    }
    let mut app = read_in(&rec, page);
    let mut log = vec![format!("{format} {rev} {page:?} {name:?} {}", rec.extension().unwrap().to_string_lossy())];
    for step in 0..14 {
        let d = &app.docs[0];
        let (na, nc, nd) = (d.osc.analog.len(), d.computed.len(), d.osc.digital.len());
        if na == 0 {
            // (Every analog channel deleted: nothing is left to do anything to.)
            return;
        }
        let any = |r: usize| if r % (na + nc) < na { ChanKey::Analog(r % (na + nc)) } else { ChanKey::Computed(r % (na + nc) - na) };
        let names: Vec<String> = (0..na).map(|i| d.osc.analog[i].id.clone()).collect();
        let what = match random(19) {
            0 => {
                let i = random(na);
                let v = &mut app.docs[0].chans[i];
                match random(9) {
                    0 => v.invert ^= true,
                    1 => v.remove_dc ^= true,
                    2 => v.visible ^= true,
                    3 => v.mode = ValueMode::Rms,
                    4 => (v.color, v.custom_color) = (Color32::from_rgb(random(256) as u8, 9, 9), true),
                    5 => v.height = Some(2.0),
                    6 => v.window = Some(Window { lo: -3.5, hi: 8.25, kind: 0 }),
                    7 => v.mode = ValueMode::Harmonic(Harm { n: 2, periods: 3, norm: Norm::OfH1 }),
                    _ => (v.on_vector, v.on_freq, v.name_style.bold) = (true, true, true),
                }
                app.docs[0].recompute_signals();
                "a flag"
            }
            1 if nc > 0 => {
                let j = random(nc);
                let c = &mut app.docs[0].computed[j];
                if c.formula == crate::merge_ui::PENDING {
                    continue;
                }
                match random(5) {
                    0 => c.invert ^= true,
                    1 => c.visible ^= true,
                    2 => (c.color, c.custom_color) = (Color32::from_rgb(3, random(256) as u8, 9), true),
                    3 => c.height = Some(3.0),
                    _ => c.on_vector ^= true,
                }
                app.docs[0].recompute_signals();
                "a formula channel's flag"
            }
            2 | 3 => {
                let (a, b) = (&names[random(na)], &names[random(na)]);
                let f = [format!("\"{a}\"*2"), format!("\"{a}\"+\"{b}\""), format!("\"{a}\"*3[kV]")][random(3)].clone();
                app.append_computed(&[(format!("K{step}"), f.clone())]);
                app.dlg.alerts.clear();
                log.push(f);
                "a formula"
            }
            4 => {
                let t = ["", "Ї", "Нота і ґ", "one\ntwo", "пари А"][random(5)];
                app.docs[0].type_record_comment(t);
                log.push(format!("type {t:?}"));
                "a comment"
            }
            5 => {
                let n = ["Їжак", "Ubb", "Напруга, фаза і", "日本", "№ 5", "Фаза", "ab\"c"][random(7)];
                let k = if random(3) == 0 { ChanKey::Digital(random(nd.max(1)).min(nd.saturating_sub(1))) } else { any(random(50)) };
                if nd == 0 || crate::chandlg::rename(&mut app.docs[0], k, n).is_err() {
                    continue;
                }
                log.push(format!("{k:?} is {n}"));
                "a name"
            }
            6 => {
                let k = any(random(50));
                if app.docs[0].pending.iter().len() > 0 {
                    continue;
                }
                app.docs[0].marks.push(Mark::level(k, 1.5, 5, 60).said("рівень \"1\""));
                app.docs[0].marks.push(Mark::moment_at(ChanKey::Analog(0), 1 + random(300)).said("м"));
                "marks"
            }
            7 => {
                let d = &mut app.docs[0];
                (d.main_cursor, d.v_shown, d.v1_placed) = (random(300), [true, false, true], true);
                d.v3_cursor = random(300);
                let i = random(na);
                d.hviz[1] = HVizir { shown: true, chan: Some(ChanKey::Analog(i)), value: 0.25 };
                "visors"
            }
            8 => {
                app.docs[0].rx_pairs.push(ChanPair { a: names[random(na)].clone(), b: names[random(na)].clone(), on: random(2) == 0 });
                "a pair"
            }
            9 | 10 if na > 1 => {
                let gone = if random(3) == 0 && nd > 0 { ChanKey::Digital(random(nd)) } else { any(random(50)) };
                let deps = random(2) == 0;
                if !app.docs[0].can_delete(&[gone]) {
                    continue;
                }
                log.push(format!("delete {} {deps}", app.docs[0].key_name(gone)));
                app.delete_channels(0, &[gone], deps);
                "a deletion"
            }
            11 => {
                let k = any(random(50));
                if !app.docs[0].can_duplicate(&[k]) {
                    continue;
                }
                app.duplicate_channels(0, &[k]);
                log.push(format!("a copy of {k:?}"));
                "a copy"
            }
            12 | 13 => {
                let i = random(na);
                if random(3) == 0 {
                    // Of another record: later, longer, at another rate.
                    let other = tempfile::tempdir().unwrap();
                    let rate = [500, 1000, 2000][random(3)];
                    super::own_set_tests::open(&mut app, &super::own_set_tests::record(other.path(), "other", rate, 600, "o"));
                    app.docs[1].selection = [ChanKey::Analog(0), ChanKey::Digital(0)].into();
                    app.active = Some(1);
                    app.copy_channels_for_merge();
                    app.close_doc_now(1);
                    app.active = Some(0);
                    app.track_settings();
                    log.push(format!("of a record at {rate}"));
                } else {
                    app.docs[0].selection = [ChanKey::Analog(i), ChanKey::Analog(random(na))].into();
                    app.copy_channels_for_merge();
                }
                app.docs[0].selection = [ChanKey::Analog(random(na))].into();
                app.paste_channels_for_merge();
                log.push(format!("paste {i}"));
                "a paste"
            }
            14 => {
                if app.docs[0].pending.is_empty() {
                    continue;
                }
                app.merge_records();
                "a merge"
            }
            15 => {
                if app.docs[0].unlike_file().any() {
                    continue;
                }
                app.docs[0].set.modified = true;
                app.dispatch(Command::Save);
                "a save"
            }
            16 => {
                let to = dir.path().join(format!("out{step}.{}", if rev == 2013 && random(2) == 0 { "cff" } else { "cfg" }));
                match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| app.save_doc_to(0, &to))) {
                    Ok(Ok(())) => {}
                    Ok(Err(e)) => panic!("seed {seed}: {log:?}: {e}"),
                    Err(_) => panic!("seed {seed}: {log:?}: save as"),
                }
                log.push(to.extension().unwrap().to_string_lossy().into_owned());
                "a save as"
            }
            17 => {
                let page = [Encoding::Cp866, Encoding::Cp1251, app.docs[0].read_enc][random(3)];
                app.apply_codepage(0, page);
                log.push(format!("{page:?}"));
                "a code page"
            }
            _ => {
                let d = &mut app.docs[0];
                match random(4) {
                    0 => _ = d.add_axis("t, с", crate::app::TimeUnit::Milli, AxisZero::Trigger, random(2) == 0),
                    1 => {
                        let k = any(random(50));
                        d.move_lanes(&[k], random(3));
                    }
                    2 => {
                        d.selection = [any(random(50)), any(random(50))].into();
                        d.combine_selected();
                    }
                    _ => d.set.tree.section_mut("Circle Chart").child_mut("Selected Block").set_str("Zone", "II & \"III\""),
                }
                "lanes"
            }
        };
        *done.entry(what).or_default() += 1;
        log.push(what.into());
        // (A channel that is none of a diagram's leaves it, as in a frame.)
        app.refresh_blocks();
        if random(3) > 0 {
            continue;
        }
        app.dlg.alerts.clear();
        let tag = format!("seed {seed}: {log:?}");
        let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| through(&mut app, dir.path())));
        let Ok((b, _out, _)) = caught else { panic!("{tag}") };
        // (So is one read in KOI8-R and shown in another page, which nobody else would show so.)
        let new = app.docs[0].unlike_file().any() || koi8 && app.docs[0].codepage != app.docs[0].read_enc;
        if !app.docs[0].pending.is_empty() {
            app.merge_records();
            log.push("merged for the comparison".into());
        }
        check(&app, &b, new.then_some(2e-4), &tag);
        *done.entry(if new { "archives of new records" } else { "archives" }).or_default() += 1;
    }
}
