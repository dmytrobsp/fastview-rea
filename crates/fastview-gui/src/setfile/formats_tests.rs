//! A Save As in every standard and data format from every one (#624). What the channels, the times and the discrete channels are
//! in the new file is compared by [`super::as_shown`] at each save; here the header, the angles, the names and what follows a
//! save.

use super::new_record_tests::again;
use super::own_set_tests::{files, new_app, open, set};
use super::{ComplexAs, SaveHow, SaveWindow, Then};
use crate::app::App;
use fvb_core::comtrade::{self, DataFormat, Encoding, FileType};
use std::path::{Path, PathBuf};

const N: usize = 300;

/// The number of the data file of analog channel `i` at sample `k`: whole ones to the ends of the type; with decimals where the
/// type has them; none for a missing sample.
fn number(t: FileType, i: usize, k: usize) -> Option<f64> {
    let wave = |amp: f64, deg: f64| amp * (std::f64::consts::TAU * k as f64 / 20.0 + deg.to_radians()).sin();
    let marks = t.rev >= 1999;
    if marks && matches!((i, k), (0, 0) | (0, 1) | (2, 77) | (2, 78)) {
        return None;
    }
    Some(match (i, k, t.data) {
        // The ends of the type.
        (2, 100, DataFormat::Int16) => if marks { -32_767.0 } else { -32_768.0 },
        (2, 101, DataFormat::Int16) => 32_767.0,
        (2, 100, DataFormat::Int32) => -2_147_483_647.0,
        (2, 101, DataFormat::Int32) => 2_147_483_646.0,
        (2, 100, DataFormat::Ascii) => -99_999.0,
        (2, 101, DataFormat::Ascii) => if marks { 99_998.0 } else { 99_999.0 },
        (2, 100, DataFormat::Float32) => -1.5e9,
        (3, _, DataFormat::Ascii) => (wave(700.0, 10.0) * 1e4).round() / 1e4,
        (3, _, DataFormat::Float32) => f64::from(wave(0.7, 10.0) as f32),
        (0, ..) => wave(9000.0, 30.0).round(),
        (1, ..) => wave(20_000.0, -20.0).round(),
        _ => wave(12_000.0, 75.0).round() + 100.0,
    })
}

/// A record of type `t` as a file of its own bytes: four analog channels on odd scales, seventeen discrete ones, two rate
/// sections, names in Ukrainian (in UTF-8 when `utf8`).
fn source(dir: &Path, t: FileType, cff: bool, utf8: bool) -> PathBuf {
    let marks = t.rev >= 1999;
    let first = match t.rev {
        1991 => "Підстанція,Реєстратор".to_string(),
        rev => format!("Підстанція,Реєстратор,{rev}"),
    };
    let mut cfg = format!("{first}\r\n21,4A,17D\r\n");
    let channels = [("Ua", "kV", "0.0123", "1.7", "0", "110000,100,P"), ("Ia", "A", "3.3e-05", "0", "12.5", "600,5,S"), ("Лі", "В", "-0.5", "12.25", "0", "1,1,S"), ("Тиск", "", "0.001", "-3", "0", "1,1,S")];
    for (i, (name, unit, a, b, skew, ratio)) in channels.into_iter().enumerate() {
        cfg += &format!("{},{name},A,ПЛ,{unit},{a},{b},{skew},-32767,32767{}\r\n", i + 1, if marks { format!(",{ratio}") } else { String::new() });
    }
    for k in 1..=17 {
        cfg += &if marks { format!("{k},Вимикач {k},,,{}\r\n", k % 2) } else { format!("{k},Вимикач {k},{}\r\n", k % 2) };
    }
    let date = if marks { "25/03/2024" } else { "03/25/24" };
    cfg += &format!("50\r\n2\r\n1000,150\r\n2000,{N}\r\n{date},10:20:30.123456\r\n{date},10:20:30.198456\r\n{}\r\n", t.data.name());
    if marks {
        cfg += "1\r\n";
    }
    if t.rev >= 2013 {
        cfg += "+2,+2\r\nB,3\r\n";
    }
    let mut dat = Vec::new();
    for k in 0..N {
        let us = if k < 150 { k * 1000 } else { 149_000 + (k - 149) * 500 };
        let bits: Vec<bool> = (0..17).map(|j| (k / (7 + j)) % 2 == 1).collect();
        if t.data == DataFormat::Ascii {
            let values: Vec<String> = (0..4).map(|i| number(t, i, k).map_or("99999".into(), |x| x.to_string())).collect();
            let bits: Vec<&str> = bits.iter().map(|b| if *b { "1" } else { "0" }).collect();
            dat.extend(format!("{},{us},{},{}\r\n", k + 1, values.join(","), bits.join(",")).into_bytes());
            continue;
        }
        dat.extend((k as u32 + 1).to_le_bytes());
        dat.extend((us as u32).to_le_bytes());
        for i in 0..4 {
            let x = number(t, i, k);
            match t.data {
                DataFormat::Int16 => dat.extend(x.map_or(i16::MIN, |x| x as i16).to_le_bytes()),
                DataFormat::Int32 => dat.extend(x.map_or(i32::MIN, |x| x as i32).to_le_bytes()),
                _ => dat.extend(x.map_or(-f32::MAX, |x| x as f32).to_le_bytes()),
            }
        }
        for word in bits.chunks(16) {
            dat.extend(word.iter().enumerate().fold(0u16, |w, (j, b)| w | u16::from(*b) << j).to_le_bytes());
        }
    }
    let text = |s: &str| comtrade::encode_text(s, if utf8 { Encoding::Utf8 } else { Encoding::Cp1251 });
    if cff {
        let path = dir.join("rec.cff");
        let head = if t.data == DataFormat::Ascii { "--- file type: DAT ASCII ---\r\n".to_string() } else { format!("--- file type: DAT {}: {} ---\r\n", t.data.name(), dat.len()) };
        std::fs::write(&path, [text(&format!("--- file type: CFG ---\r\n{cfg}{head}")), dat].concat()).unwrap();
        return path;
    }
    let path = dir.join("rec.cfg");
    std::fs::write(&path, text(&cfg)).unwrap();
    std::fs::write(path.with_extension("dat"), dat).unwrap();
    path
}

fn types() -> impl Iterator<Item = FileType> {
    FileType::REVISIONS.into_iter().flat_map(|rev| FileType::DATA.map(|data| FileType { rev, data }))
}

/// The lines of the `.cfg` of `path`, a `.cff`'s too.
fn cfg_lines(path: &Path) -> Vec<String> {
    let text = comtrade::decode_bytes(&std::fs::read(path).unwrap(), Encoding::Cp1251);
    let lines = text.lines().skip_while(|l| l.contains("--- file type: CFG"));
    lines.take_while(|l| !l.starts_with("--- ")).map(str::to_string).collect()
}

/// The header is one of its revision: the fields of the lines, the dates, the lines after the type.
fn assert_header(path: &Path, t: FileType) {
    let l = cfg_lines(path);
    let fields = |k: usize| l[k].split(',').count();
    let (na, nd) = (l[1].split(',').nth(1).unwrap().trim_end_matches('A').parse::<usize>().unwrap(), 17);
    assert_eq!(fields(0), if t.rev == 1991 { 2 } else { 3 }, "{t:?}: {}", l[0]);
    assert!(t.rev == 1991 || l[0].ends_with(&format!(",{}", t.rev)), "{}", l[0]);
    assert!((2..2 + na).all(|k| fields(k) == if t.rev == 1991 { 10 } else { 13 }), "{t:?}");
    assert!((2 + na..2 + na + nd).all(|k| fields(k) == if t.rev == 1991 { 3 } else { 5 }), "{t:?}");
    let rates: usize = l[3 + na + nd].parse().unwrap();
    let k = 4 + na + nd + rates.max(1);
    assert_eq!(l[k], if t.rev == 1991 { "03/25/24,10:20:30.123456" } else { "25/03/2024,10:20:30.123456" }, "{t:?}");
    assert_eq!(l[k + 2], t.data.name());
    assert_eq!(l.len(), k + match t.rev { 1991 => 3, 1999 => 4, _ => 6 }, "{t:?}");
}

/// Every pair of a source of the data format `data` and a target: the header is the target's, the names, ratios and angles are
/// there, the original's files are as they were, and the document goes on as a record of the new type.
fn every_target(data: DataFormat) {
    let (mut done, mut failed) = (0, Vec::new());
    for from in FileType::REVISIONS.map(|rev| FileType { rev, data }) {
        for (from_cff, utf8) in [(false, false), (false, true), (true, true)] {
            if (from_cff || utf8) && from.rev < 2013 {
                continue;
            }
            for to in types() {
                for cff in [false, true] {
                    if cff && to.rev < 2013 || !to.exists() && to != from {
                        continue;
                    }
                    let tag = format!("{from:?} cff {from_cff} utf8 {utf8} to {to:?} cff {cff}");
                    match std::panic::catch_unwind(|| one_pair((from, from_cff, utf8), (to, cff), &tag)) {
                        Ok(saved) => done += usize::from(saved),
                        Err(e) => failed.push(format!("{tag}: {}", e.downcast_ref::<String>().cloned().or(e.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default())),
                    }
                }
            }
        }
    }
    assert!(failed.is_empty(), "{} fail:\n{}", failed.len(), failed.join("\n"));
    assert!(done >= 55, "{done}");
}

#[test]
fn ascii_is_saved_as_every_type() {
    every_target(DataFormat::Ascii);
}

#[test]
fn binary_is_saved_as_every_type() {
    every_target(DataFormat::Int16);
}

#[test]
fn binary32_is_saved_as_every_type() {
    every_target(DataFormat::Int32);
}

#[test]
fn float32_is_saved_as_every_type() {
    every_target(DataFormat::Float32);
}

fn one_pair((from, from_cff, utf8): (FileType, bool, bool), (to, cff): (FileType, bool), tag: &str) -> bool {
    let dir = tempfile::tempdir().unwrap();
    let path = source(dir.path(), from, from_cff, utf8);
    let mut app = new_app();
    open(&mut app, &path);
    let window = SaveWindow::of(&mut app.docs[0], Encoding::Cp1251, Then::default());
    // A 1991 binary file has one rate for all of its samples.
    let one_rate = |t: FileType| t.rev == 1991 && t.data != DataFormat::Ascii;
    let said = to == from || !one_rate(to) || one_rate(from);
    assert_eq!(window.offers(to), said, "{tag}");
    if !said {
        return false;
    }
    app.append_computed(&[("Сума".into(), "Ua+Ia*3".into()), ("Z".into(), "Mod:(Ua/Ia)[Ohm]".into())]).unwrap();
    let own = files(dir.path(), "rec");
    let phasors = app.docs[0].computed[1].raw_phasors.clone().unwrap();
    let before = app.docs[0].osc.clone();
    let target = dir.path().join(if cff { "new.cff" } else { "new.cfg" });
    app.save_doc_with(0, &target, SaveHow { file: to, complex: ComplexAs::One }).unwrap_or_else(|e| panic!("{tag}: {e}"));
    assert_eq!(files(dir.path(), "rec"), own, "{tag}: the original");
    assert_header(&target, to);
    let check = |app: &App, tag: &str| {
        let d = &app.docs[0];
        let names: Vec<&str> = d.osc.analog.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(names, ["Ua", "Ia", "Лі", "Тиск", "Сума", "Z"], "{tag}");
        assert_eq!((d.osc.digital[16].id.as_str(), d.osc.station.as_str(), d.osc.analog[0].ccbm.as_str()), ("Вимикач 17", "Підстанція", "ПЛ"), "{tag}");
        for (a, b) in d.osc.analog.iter().zip(&before.analog) {
            assert_eq!((&a.unit, a.skew), (&b.unit, b.skew), "{tag}: {}", a.id);
            if to.rev >= 1999 {
                assert_eq!((a.primary, a.secondary, a.is_primary), (b.primary, b.secondary, b.is_primary), "{tag}: {}", a.id);
            }
        }
        // The impedance has its angle, but where the file lacks a value.
        let z = d.osc.analog[5].known_phasors().unwrap_or_else(|| panic!("{tag}: no angle"));
        let kept: Vec<_> = z.iter().zip(&phasors).filter(|(a, _)| a.is_finite()).collect();
        assert!(kept.len() > N / 2 && kept.iter().all(|(a, b)| (**a - **b).norm() <= 2e-3 * b.norm()), "{tag}: {} angles", kept.len());
    };
    check(&app, tag);
    let mut file = again(&target);
    check(&file, &format!("{tag}, opened"));
    // It is the document's own file now.
    app.docs[0].chans[0].invert = true;
    app.docs[0].recompute_signals();
    assert!(app.save_active(), "{tag}");
    assert!(again(&target).docs[0].chans[0].invert, "{tag}");
    file.append_computed(&[("More".into(), "Ua*2".into())]).unwrap();
    file.save_doc_to(0, &dir.path().join(if cff { "third.cff" } else { "third.cfg" })).unwrap();
    assert_eq!(file.docs[0].osc.file_type(), to, "{tag}");
    true
}

fn save_as(app: &mut App, to: FileType, path: &Path) {
    app.save_doc_with(0, path, SaveHow { file: to, complex: ComplexAs::One }).unwrap();
}

const fn file(rev: i32, data: DataFormat) -> FileType {
    FileType { rev, data }
}

/// A record with the lines of the `.cfg` changed.
fn changed(dir: &Path, t: FileType, change: &[(&str, &str)]) -> App {
    let path = source(dir, t, false, false);
    let mut text = comtrade::decode_bytes(&std::fs::read(&path).unwrap(), Encoding::Cp1251);
    for (a, b) in change {
        assert!(text.contains(a), "{a}");
        text = text.replace(a, b);
    }
    std::fs::write(&path, comtrade::encode_text(&text, Encoding::Cp1251)).unwrap();
    let mut app = new_app();
    open(&mut app, &path);
    app
}

/// The start and the trigger are the same moments: a year that two digits cannot say has four in a 1991 file (one of 1998 has
/// two), digits past a
/// microsecond are cut before 2013, a date that is none stays, and at 2013 the zone of a record that says none is not made up.
#[test]
fn the_moments_of_a_record_go_along() {
    let stamps = |app: &App| {
        let s = &app.docs[0].osc.stamps;
        [&s.start_date, &s.start_time, &s.trigger_date, &s.time_code, &s.tmq_code].map(|t| t.to_string())
    };
    let whole = file(1999, DataFormat::Ascii);
    for (date, to, want) in [("25/03/1998", 1991, "03/25/98"), ("25/03/1968", 1991, "03/25/1968"), ("05/03/2024", 1991, "03/05/24"), ("05/03/2024", 2013, "05/03/2024"), ("", 1991, ""), ("00/00/0000", 2013, "00/00/0000")] {
        let dir = tempfile::tempdir().unwrap();
        let mut app = changed(dir.path(), whole, &[("25/03/2024", date)]);
        save_as(&mut app, file(to, DataFormat::Ascii), &dir.path().join("new.cfg"));
        let (code, quality) = if to == 2013 { ("x", "F") } else { ("", "") };
        assert_eq!(stamps(&app), [want, "10:20:30.123456", want, code, quality], "{date} at {to}");
    }
    let dir = tempfile::tempdir().unwrap();
    let mut app = changed(dir.path(), file(2013, DataFormat::Int16), &[("10:20:30.123456", "10:20:30.123456789")]);
    assert_eq!(app.docs[0].osc.stamp_per_second(), 1e9);
    save_as(&mut app, whole, &dir.path().join("new.cfg"));
    assert_eq!(stamps(&app), ["25/03/2024", "10:20:30.123456", "25/03/2024", "", ""]);
}

/// A record of 1998 whose date has two digits is one of 1998: as it is shown, in another standard, and beside a record that
/// says the year in full.
#[test]
fn a_record_of_the_last_century() {
    let (old, new) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let mut app = changed(old.path(), file(1991, DataFormat::Ascii), &[("03/25/24", "03/25/98")]);
    assert_eq!(crate::recdlg::stamp_texts(&app.docs[0].osc, true).0, "25/03/1998, 10:20:30.123456");
    save_as(&mut app, file(2013, DataFormat::Ascii), &old.path().join("new.cfg"));
    assert_eq!(app.docs[0].osc.stamps.start_date, "25/03/1998");
    let mut app = changed(old.path(), file(1991, DataFormat::Ascii), &[("03/25/24", "03/25/98")]);
    app.docs[0].selection = [crate::app::ChanKey::Analog(0)].into();
    app.copy_channels_for_merge();
    let text = app.clip.get().unwrap();
    let mut into = changed(new.path(), file(1999, DataFormat::Ascii), &[("25/03/2024,10:20:30.123456", "25/03/1998,10:20:30.023456")]);
    assert!(into.clip.put(Some(&text), None));
    into.paste_channels_for_merge();
    let own = &into.docs[0].osc.stamps;
    let own = comtrade::stamp_seconds(&own.start_date, &own.start_time, 1999).unwrap();
    assert!((into.docs[0].pending[0].start.unwrap() - own - 0.1).abs() < 1e-5, "by their start times");
}

/// A file that cannot say when the samples are is not offered: 1991 has one rate for a binary record and cannot tell a pause of
/// 35 minutes in one, and no revision has half a microsecond in its stamps but 2013 with nine digits.
#[test]
fn a_type_that_loses_the_times_is_off() {
    let offers = |app: &mut App| {
        let w = SaveWindow::of(&mut app.docs[0], Encoding::Cp1251, Then::default());
        (types().filter(|t| w.offers(*t)).collect::<Vec<_>>(), w)
    };
    let dir = tempfile::tempdir().unwrap();
    let mut app = changed(dir.path(), file(1999, DataFormat::Ascii), &[]);
    let (all, _) = offers(&mut app);
    assert!(!all.contains(&file(1991, DataFormat::Int16)) && all.len() == 7, "{all:?}");
    // One rate: every type there is.
    app.docs[0].osc.rate_segs = vec![(1000.0, N)];
    app.docs[0].osc.time = (0..N).map(|k| k as f64 / 1000.0).collect();
    assert_eq!(offers(&mut app).0.len(), 8);
    // Forty minutes, by its stamps.
    app.docs[0].osc.rate_segs = vec![(0.0, N)];
    app.docs[0].osc.time = (0..N).map(|k| k as f64 * 8.0).collect();
    assert_eq!(offers(&mut app).0.len(), 8, "its length is no matter");
    // A pause of forty minutes.
    app.docs[0].osc.time = (0..N).map(|k| k as f64 / 1000.0 + if k < N / 2 { 0.0 } else { 2400.0 }).collect();
    let (all, mut w) = offers(&mut app);
    assert!(all.len() == 7 && !all.contains(&file(1991, DataFormat::Int16)), "{all:?}");
    w.choose_rev(1991);
    assert_eq!(w.how.file, file(1991, DataFormat::Ascii), "the type it has there");
    // Two samples in a microsecond.
    app.docs[0].osc.time = (0..N).map(|k| k as f64 * 5e-7).collect();
    assert_eq!(offers(&mut app).0, [file(1999, DataFormat::Ascii)], "its own only");
}

/// A record timed by its stamps in tens of microseconds keeps every type it has, with a paste between them too: the stamps of
/// another type are in microseconds.
#[test]
fn a_multiplier_does_not_go_along() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = changed(dir.path(), file(1999, DataFormat::Int16), &[("BINARY\r\n1\r\n", "BINARY\r\n10\r\n")]);
    let d = &mut app.docs[0];
    d.osc.rate_segs = vec![(0.0, N)];
    d.osc.time = (0..N).map(|k| k as f64 * 833e-6).collect();
    assert_eq!(d.osc.time_mult, 10.0);
    let w = SaveWindow::of(d, Encoding::Cp1251, Then::default());
    assert_eq!(types().filter(|t| w.offers(*t)).count(), 8);
    assert_eq!(d.osc.time_mult, 10.0);
    save_as(&mut app, file(2013, DataFormat::Int16), &dir.path().join("new.cfg"));
    assert!(app.docs[0].osc.time_mult == 1.0 && (app.docs[0].osc.time[7] - 7.0 * 833e-6).abs() < 1e-9);
}

/// The window starts with the record's own type and kind of file; another standard moves a choice it does not have.
#[test]
fn the_window_moves_a_choice_that_is_not_there() {
    let dir = tempfile::tempdir().unwrap();
    let path = source(dir.path(), file(2013, DataFormat::Float32), true, true);
    let mut app = new_app();
    open(&mut app, &path);
    app.docs[0].chans[3].adc_counts = true;
    app.docs[0].recompute_signals();
    app.track_settings();
    app.docs[0].set.modified = false;
    app.ask_save_as(0, |_, _, _| {});
    let w = app.setfile.window.as_mut().unwrap();
    assert_eq!((w.how.file, w.cff, w.notes()), (file(2013, DataFormat::Float32), true, vec![]));
    assert!(!w.has_vectors() && !w.offers(file(1999, DataFormat::Int32)));
    w.choose_rev(1999);
    assert_eq!((w.how.file, w.cff), (file(1999, DataFormat::Int16), false));
    w.choose_rev(2013);
    assert_eq!((w.how.file, w.cff), (file(2013, DataFormat::Int16), false), "it stays there");
    w.choose_rev(1991);
    assert_eq!(w.how.file, file(1991, DataFormat::Ascii), "two rates: no BINARY of 1991");
    // What is lost there: two channels keep no numbers, the marks, the ratios, the zone.
    app.note_save_choice();
    let tr = |key: &str| crate::i18n::tr(key);
    let rounded = crate::i18n::tr_args("save-note-rounded", &[("count", 2.into()), ("part", "0.0003".into())]);
    assert_eq!(app.setfile.window.as_ref().unwrap().notes(), [rounded, crate::i18n::tr_args("save-note-counts", &[("names", "Тиск".into())]), tr("save-note-missing"), tr("save-note-ratios"), tr("save-note-zone")]);
    // The window changed nothing of the document, nor does Esc.
    app.answer_save_window(&eframe::egui::Context::default(), false);
    let own = again(&path);
    let (a, b) = (&app.docs[0].osc, &own.docs[0].osc);
    assert!(a.file_type() == b.file_type() && a.stamps == b.stamps && a.analog.iter().zip(&b.analog).all(|(a, b)| a.samples == b.samples && a.decimals == b.decimals));
    assert!(app.setfile.window.is_none() && !app.docs[0].set.modified);
}

/// The file dialog has the one file type chosen in the window, and a new name for a file of another type.
#[test]
fn the_file_dialog_has_the_type_chosen() {
    use crate::sysdlg::testing;
    let _gate = testing::gate();
    for (rev, cff, want, kind) in [(1999, false, "rec", "cfg"), (2013, false, "rec_new.cfg", "cfg"), (2013, true, "rec_new.cff", "cff")] {
        let dir = tempfile::tempdir().unwrap();
        let mut app = changed(dir.path(), file(1999, DataFormat::Int16), &[]);
        app.save_active_as();
        let w = app.setfile.window.as_mut().unwrap();
        w.choose_rev(rev);
        w.cff = cff;
        app.answer_save_window(&eframe::egui::Context::default(), true);
        let (_, name, ext) = testing::PROPOSED.take().unwrap();
        assert_eq!((name.as_str(), ext.as_str()), (want, kind));
    }
}

/// A save that fails leaves the document a record of its own type.
#[test]
fn a_failed_save_leaves_the_type() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = changed(dir.path(), file(1991, DataFormat::Int16), &[]);
    let was = app.docs[0].osc.clone();
    let how = SaveHow { file: file(2013, DataFormat::Float32), complex: ComplexAs::One };
    assert!(app.save_doc_with(0, &dir.path().join("no/such/folder/new.cfg"), how).is_err());
    let now = &app.docs[0].osc;
    assert_eq!((now.file_type(), &now.stamps, &now.rev_text, &now.format), (was.file_type(), &was.stamps, &was.rev_text, &was.format));
    assert_eq!(app.docs[0].codepage, Encoding::Cp1251);
}

/// A record whose only Cyrillic name would read as UTF-8 at 2013, and one read in the code page 866.
#[test]
fn names_are_read_back_whatever_their_code_page() {
    let latin = [("Підстанція", "S"), ("Реєстратор", "D"), ("Вимикач", "Q"), ("Тиск", "P"), (",В,", ",V,"), ("ПЛ", "L")];
    let dir = tempfile::tempdir().unwrap();
    let mut app = changed(dir.path(), file(1999, DataFormat::Int16), &latin);
    save_as(&mut app, file(2013, DataFormat::Int16), &dir.path().join("new.cfg"));
    for app in [&app, &again(&dir.path().join("new.cfg"))] {
        assert_eq!(app.docs[0].osc.analog[2].id, "Лі");
    }
    let dir = tempfile::tempdir().unwrap();
    let path = source(dir.path(), file(1999, DataFormat::Int16), false, false);
    let text = comtrade::decode_bytes(&std::fs::read(&path).unwrap(), Encoding::Cp1251).replace(['і', 'І'], "и").replace('є', "е").replace("ПЛ", "L").replace(",В,", ",V,");
    std::fs::write(&path, comtrade::encode_text(&text, Encoding::Cp866)).unwrap();
    let mut app = new_app();
    app.encoding = Encoding::Cp866;
    open(&mut app, &path);
    assert_eq!(app.docs[0].osc.analog[3].id, "Тиск");
    for (rev, name) in [(2013, "a.cfg"), (1991, "b.cfg")] {
        save_as(&mut app, file(rev, DataFormat::Ascii), &dir.path().join(name));
        assert_eq!((app.docs[0].osc.analog[3].id.as_str(), app.docs[0].osc.digital[0].id.as_str()), ("Тиск", "Вимикач 1"), "{rev}");
    }
}

/// Pasted channels go into the new type too, and what is merged later into the record it has become.
#[test]
fn a_paste_and_a_merge_with_another_type() {
    for to in [file(2013, DataFormat::Float32), file(2013, DataFormat::Int32), file(1999, DataFormat::Ascii), file(1991, DataFormat::Ascii)] {
        let dir = tempfile::tempdir().unwrap();
        let mut app = changed(dir.path(), file(1999, DataFormat::Int16), &[]);
        let paste = |app: &mut App| {
            app.docs[0].selection = [crate::app::ChanKey::Analog(1), crate::app::ChanKey::Digital(3)].into();
            app.copy_channels_for_merge();
            app.paste_channels_for_merge();
            app.docs[0].set_merge_offset(-0.02);
        };
        paste(&mut app);
        save_as(&mut app, to, &dir.path().join("new.cfg"));
        assert_eq!((app.docs[0].osc.analog.len(), app.docs[0].osc.digital.len(), app.docs[0].pending.len()), (5, 18, 0));
        paste(&mut app);
        app.merge_records();
        app.save_doc_to(0, &dir.path().join("more.cfg")).unwrap();
        let last = again(&dir.path().join("more.cfg"));
        for app in [&app, &last] {
            assert_eq!((app.docs[0].osc.file_type(), app.docs[0].osc.analog.len()), (to, 6), "{to:?}");
        }
    }
}

/// A line of 90 kV with a load of `load` amperes and a fault of 6.1 kA in numbers of many digits, as a record of `t`.
fn high_voltage(dir: &Path, t: FileType, load: f64) -> PathBuf {
    let marks = t.rev >= 1999;
    let end = if marks { ",1,1,S" } else { "" };
    let date = if marks { "25/03/2024" } else { "03/25/24" };
    let mut cfg = format!("S,D{}\r\n2,2A,0D\r\n1,U,A,,V,1,0,0,0,0{end}\r\n2,I,A,,A,1,0,0,0,0{end}\r\n50\r\n1\r\n1000,600\r\n{date},10:20:30.0\r\n{date},10:20:30.3\r\n{}\r\n", if marks { format!(",{}", t.rev) } else { String::new() }, t.data.name());
    cfg += match t.rev {
        1991 => "",
        1999 => "1\r\n",
        _ => "1\r\n0,0\r\nB,3\r\n",
    };
    let mut dat = Vec::new();
    for k in 0..600u32 {
        let wave = |amp: f64, deg: f64| amp * std::f64::consts::SQRT_2 * (std::f64::consts::TAU * f64::from(k) / 20.0 + deg.to_radians()).sin();
        let (u, i) = if k < 350 { (wave(90_000.0, 10.0), wave(load, -21.0)) } else { (wave(20_000.0, 10.0), wave(6100.0, -65.0)) };
        if t.data == DataFormat::Ascii {
            dat.extend(format!("{},{},{u:.4},{i:.4}\r\n", k + 1, k * 1000).into_bytes());
        } else {
            dat.extend([(k + 1).to_le_bytes(), (k * 1000).to_le_bytes(), (u as f32).to_le_bytes(), (i as f32).to_le_bytes()].concat());
        }
    }
    let path = dir.join("rec.cfg");
    std::fs::write(&path, cfg).unwrap();
    std::fs::write(path.with_extension("dat"), dat).unwrap();
    path
}

const VECTORS: [&str; 5] = ["Mod:(U/I)[Ohm]", "(U/I)[Ohm]", "Mod:(U*I)[VA]", "Mod:(U/I/1000)[kOhm]", "Mod:(U/(I+3))[Ohm]"];

/// The angle of a vector channel is in the new file though the channels it is worked out from are rounded there; a second
/// time, too, from there into another type. A formula that is not the channel's gives it none.
#[test]
fn an_angle_outlives_the_rounding_of_its_channels() {
    let mut lost = Vec::new();
    for from in [file(1999, DataFormat::Ascii), file(1991, DataFormat::Ascii), file(2013, DataFormat::Float32), file(2013, DataFormat::Ascii)] {
        for formula in VECTORS {
            for to in types().filter(|t| t.exists()) {
                let tag = format!("{formula} {from:?} to {to:?}");
                let dir = tempfile::tempdir().unwrap();
                let mut app = new_app();
                open(&mut app, &high_voltage(dir.path(), from, 423.0));
                app.append_computed(&[("Z".into(), formula.into())]).unwrap();
                let c = &app.docs[0].computed[0];
                let k = fvb_core::units::normalize(&c.unit).mult;
                let was: Vec<_> = c.raw_phasors.as_ref().unwrap().iter().map(|z| z * k).collect();
                let (first, second) = (dir.path().join("new.cfg"), dir.path().join("second.cfg"));
                save_as(&mut app, to, &first);
                let mut next = again(&first);
                save_as(&mut next, if to == file(1999, DataFormat::Int16) { file(1991, DataFormat::Ascii) } else { file(1999, DataFormat::Int16) }, &second);
                for (app, what) in [(&app, "tab"), (&again(&first), "opened"), (&next, "on"), (&again(&second), "on, opened")] {
                    let z = app.docs[0].osc.analog[2].known_phasors();
                    let right = z.is_some_and(|z| z.iter().zip(&was).filter(|(a, _)| a.is_finite()).all(|(a, b)| (a - b).norm() <= 0.01 * b.norm()) && z.iter().filter(|z| z.is_finite()).count() > 500);
                    if !right {
                        lost.push(format!("{tag}, {what}: {}", z.is_some()));
                    }
                }
                // Another formula in the settings.
                let own = set(dir.path(), "new");
                let other = |f: &str| f.replace("U/", "1.2*U/").replace("U*I", "U*I*1.2");
                assert!(rewrite(&first, &own, &other, &[]) > 0, "{tag}");
                assert!(again(&first).docs[0].osc.analog[2].known_phasors().is_none(), "{tag}: another formula");
            }
        }
    }
    assert!(lost.is_empty(), "{} are lost:\n{}", lost.len(), lost.join("\n"));
}

/// Notes of the window for `how` chosen.
fn notes(app: &mut App, how: SaveHow) -> Vec<String> {
    app.ask_save_as(0, |_, _, _| {});
    app.setfile.window.as_mut().unwrap().how = how;
    app.note_save_choice();
    let notes = app.setfile.window.as_ref().unwrap().notes();
    app.answer_save_window(&eframe::egui::Context::default(), false);
    notes
}

/// No data from the first sample on, a load over the limit before a fault: nothing in a 1991 file reads as 0 Ohm there, of the curve
/// or of the two parts, the angle is kept, and the window tells of what stands there.
#[test]
fn no_data_from_the_start_is_no_fault() {
    for complex in [ComplexAs::One, ComplexAs::Two] {
        for data in [DataFormat::Int16, DataFormat::Ascii] {
            let tag = format!("{complex:?} {data:?}");
            let dir = tempfile::tempdir().unwrap();
            let mut cfg = "S,D,1999\r\n2,2A,0D\r\n1,U,,,V,1,0,0,0,0,1,1,S\r\n2,I,,,A,1,0,0,0,0,1,1,S\r\n50\r\n1\r\n1000,2200\r\n".to_string();
            cfg += "25/03/2024,10:20:30.0\r\n25/03/2024,10:20:32.0\r\nASCII\r\n1\r\n";
            let row = |k: u32| {
                let wave = |amp: f64, deg: f64| amp * std::f64::consts::SQRT_2 * (std::f64::consts::TAU * f64::from(k) / 20.0 + deg.to_radians()).sin();
                let (u, i) = if k < 2000 { (wave(90_000.0, 10.0), wave(5.0, -21.0)) } else { (wave(20_000.0, 10.0), wave(6100.0, -65.0)) };
                format!("{},{},{u:.4},{i:.4}\r\n", k + 1, k * 1000)
            };
            let path = dir.path().join("rec.cfg");
            std::fs::write(&path, cfg).unwrap();
            std::fs::write(path.with_extension("dat"), (0..2200).map(row).collect::<String>()).unwrap();
            let mut app = new_app();
            open(&mut app, &path);
            app.append_computed(&[("Z".into(), "Mod:(U/I)[Ohm]".into())]).unwrap();
            let (first, old) = (dir.path().join("first.cfg"), dir.path().join("old.cfg"));
            app.save_doc_with(0, &first, SaveHow { file: file(1999, DataFormat::Int16), complex }).unwrap();
            let mut app = again(&first);
            assert!((0..1990).all(|k| app.docs[0].osc.analog[2].is_missing(k)), "{tag}: no data");
            let how = SaveHow { file: file(1991, data), complex: ComplexAs::One };
            let said = notes(&mut app, how).join("\n");
            assert!(said.contains("1991") && said.contains(if complex == ComplexAs::One { "Z —" } else { "Z R —" }), "{tag}: {said}");
            app.save_doc_with(0, &old, how).unwrap();
            for d in [&app.docs[0], &again(&old).docs[0]] {
                let parts = &d.osc.analog[2..];
                assert_eq!(parts.len(), if complex == ComplexAs::One { 1 } else { 2 });
                for c in parts {
                    assert!((0..1990).all(|k| c.samples[k] >= 99.0), "{tag}: {} from {}", c.id, c.samples[0]);
                }
                let fault = parts.iter().map(|c| c.samples[2150] * c.samples[2150]).sum::<f64>().sqrt();
                assert!((fault - 20_000.0 / 6100.0).abs() < 0.1, "{tag}: {fault}");
                assert_eq!(parts[0].known_phasors().is_some(), complex == ComplexAs::One, "{tag}: the angle");
            }
        }
    }
}

/// Where the angle cannot be kept the window says so, and only there: a load under a step of a
/// BINARY file, beside a fault of thousands of amperes.
#[test]
fn the_window_says_that_an_angle_is_lost() {
    let mut seen = [0, 0];
    for load in [0.1, 1.0, 423.0] {
        for formula in VECTORS {
            for to in types().filter(|t| t.exists() && *t != file(2013, DataFormat::Float32)) {
                let dir = tempfile::tempdir().unwrap();
                let mut app = new_app();
                open(&mut app, &high_voltage(dir.path(), file(2013, DataFormat::Float32), load));
                app.append_computed(&[("Z".into(), formula.into())]).unwrap();
                let how = SaveHow { file: to, complex: ComplexAs::One };
                let said = notes(&mut app, how).contains(&crate::i18n::tr_args("save-note-no-angle", &[("names", "Z".into())]));
                let new = dir.path().join("new.cfg");
                save_as(&mut app, to, &new);
                let lost = again(&new).docs[0].osc.analog[2].known_phasors().is_none();
                assert_eq!(said, lost, "{formula} {load} A to {to:?}");
                seen[usize::from(lost)] += 1;
            }
        }
    }
    assert!(seen[0] > 60 && seen[1] > 0, "{seen:?}");
}

/// The settings of the channels go along whatever the names are: some read as another code page when the record is opened, and
/// their sections are found as they are then.
#[test]
fn settings_are_found_under_names_that_read_as_another_code_page() {
    for names in [["3І0", "Іа/Ів", "Лі/Ї", "3Ї0"], ["Іа", "Ів", "Іс", "3І0"], ["Ua", "Ia", "Лі", "Тиск"]] {
        for (from, utf8) in [(2013, true), (2013, false), (1999, false)] {
            for to in [1991, 1999, 2013] {
                let tag = format!("{names:?} {from} utf8 {utf8} to {to}");
                let dir = tempfile::tempdir().unwrap();
                let path = source(dir.path(), file(from, DataFormat::Int16), false, utf8);
                let page = if utf8 { Encoding::Utf8 } else { Encoding::Cp1251 };
                let mut text = comtrade::decode_bytes(&std::fs::read(&path).unwrap(), page).replace("Підстанція", "S").replace("Реєстратор", "D").replace("Вимикач", "Q").replace("ПЛ", "L").replace(",В,", ",V,");
                for (i, (old, new)) in ["Ua", "Ia", "Лі", "Тиск"].into_iter().zip(names).enumerate() {
                    text = text.replace(&format!("{},{old},", i + 1), &format!("{},{new},", i + 1));
                }
                std::fs::write(&path, comtrade::encode_text(&text, page)).unwrap();
                let mut app = new_app();
                open(&mut app, &path);
                app.apply_codepage(0, page);
                let shown: Vec<String> = app.docs[0].osc.analog.iter().map(|c| c.id.clone()).collect();
                let d = &mut app.docs[0];
                (d.chans[0].invert, d.chans[1].adc_counts, d.chans[2].remove_dc, d.chans[3].invert) = (true, true, true, true);
                d.recompute_signals();
                let new = dir.path().join("new.cfg");
                save_as(&mut app, file(to, DataFormat::Ascii), &new);
                for (app, what) in [(&app, "tab"), (&again(&new), "opened")] {
                    let d = &app.docs[0];
                    let flags: Vec<_> = d.chans.iter().map(|c| (c.invert, c.adc_counts, c.remove_dc)).collect();
                    assert_eq!(flags, [(true, false, false), (false, true, false), (false, false, true), (true, false, false)], "{tag}, {what}");
                    let now: Vec<String> = d.osc.analog.iter().map(|c| c.id.clone()).collect();
                    assert_eq!(now, shown, "{tag}, {what}");
                }
            }
        }
    }
}

/// A record without a station or a device is read back as it is, of every revision: the revision keeps its place in the first
/// line, and the line is there.
#[test]
fn a_record_without_a_station_is_read_back() {
    for (station, device) in [("", ""), ("S", ""), ("", "D")] {
        for to in [1991, 1999, 2013] {
            for from in [1991, 1999, 2013] {
                let dir = tempfile::tempdir().unwrap();
                let first = format!("{station},{device}");
                let mut app = changed(dir.path(), file(from, DataFormat::Int16), &[("Підстанція,Реєстратор", if from == 1991 && first == "," { " ,x" } else { &first })]);
                (app.docs[0].osc.station, app.docs[0].osc.device) = (station.into(), device.into());
                save_as(&mut app, file(to, DataFormat::Ascii), &dir.path().join("new.cfg"));
                for app in [&app, &again(&dir.path().join("new.cfg"))] {
                    let o = &app.docs[0].osc;
                    assert_eq!((o.station.as_str(), o.device.as_str(), o.file_type().rev), (station, device, to), "{first:?} {from} to {to}");
                }
            }
        }
    }
}

/// With a paste that waits the choices are judged by the times after the merge: one that gives the record a second rate, or
/// a pause a file cannot tell.
#[test]
fn a_waiting_paste_counts_in_the_choices() {
    let offers = |app: &mut App| types().filter(|t| SaveWindow::of(&mut app.docs[0], Encoding::Cp1251, Then::default()).offers(*t)).collect::<Vec<_>>();
    let dir = tempfile::tempdir().unwrap();
    let mut app = changed(dir.path(), file(1991, DataFormat::Ascii), &[]);
    // Stamps 20 s apart from the start on. The channel pasted comes from the same record with a pause of more than 35 minutes in
    // it, past the record's end.
    let d = &mut app.docs[0];
    d.osc.rate_segs = vec![(0.05, 100)];
    d.osc.time.truncate(100);
    d.osc.time.iter_mut().enumerate().for_each(|(k, t)| *t = k as f64 * 20.0);
    d.osc.analog.iter_mut().for_each(|c| c.samples.truncate(100));
    d.osc.digital.iter_mut().for_each(|c| c.samples.truncate(100));
    d.osc.set_rate_r(0.0);
    d.recompute_signals();
    let before = offers(&mut app);
    app.docs[0].selection = [crate::app::ChanKey::Analog(1)].into();
    app.docs[0].osc.time.iter_mut().skip(50).for_each(|t| *t += 5000.0);
    app.copy_channels_for_merge();
    app.docs[0].osc.time.iter_mut().skip(50).for_each(|t| *t -= 5000.0);
    app.paste_channels_for_merge();
    let waiting = offers(&mut app);
    let pending = app.docs[0].pending.len();
    app.merge_records();
    assert_eq!(waiting, offers(&mut app), "as after the merge");
    assert!(pending == 1 && waiting != before && !waiting.contains(&file(1991, DataFormat::Int16)), "{before:?} {waiting:?}");
}

/// Another formula is refused, however short the fault is that tells it from the channel's own, and however little of the
/// channel has a value.
#[test]
fn another_formula_is_refused_beside_a_short_fault() {
    let phases = |k: u32, load: f64, a_fault: bool| -> Vec<f64> {
        let wave = |amp: f64, deg: f64| amp * std::f64::consts::SQRT_2 * (std::f64::consts::TAU * f64::from(k) / 20.0 + deg.to_radians()).sin();
        let fault = a_fault && (1500..1600).contains(&k);
        let (u, i, lag) = if fault { (20_000.0, 6100.0, 75.0) } else { (90_000.0, load, 31.0) };
        vec![wave(u, 10.0), wave(i, 10.0 - lag), wave(90_000.0, -110.0), wave(load, -141.0)]
    };
    for load in [423.0, 3.0, 0.5] {
        let dir = tempfile::tempdir().unwrap();
        let mut cfg = "S,D,1999\r\n4,4A,0D\r\n".to_string();
        for (n, (name, unit)) in [("Ua", "V"), ("Ia", "A"), ("Ub", "V"), ("Ib", "A")].into_iter().enumerate() {
            cfg += &format!("{},{name},,,{unit},1,0,0,0,0,1,1,S\r\n", n + 1);
        }
        cfg += "50\r\n1\r\n1000,3000\r\n25/03/2024,10:20:30.0\r\n25/03/2024,10:20:31.5\r\nASCII\r\n1\r\n";
        let dat: String = (0..3000).map(|k| format!("{},{},{}\r\n", k + 1, k * 1000, phases(k, load, true).iter().map(|v| format!("{v:.4}")).collect::<Vec<_>>().join(","))).collect();
        let path = dir.path().join("rec.cfg");
        std::fs::write(&path, cfg).unwrap();
        std::fs::write(path.with_extension("dat"), dat).unwrap();
        let mut app = new_app();
        open(&mut app, &path);
        app.append_computed(&[("Z".into(), "Mod:(Ua/Ia)[Ohm]".into())]).unwrap();
        let new = dir.path().join("new.cfg");
        save_as(&mut app, file(1999, DataFormat::Int16), &new);
        let angle = || again(&new).docs[0].osc.analog[4].known_phasors().is_some();
        let own = set(dir.path(), "new");
        let kept = angle();
        assert!(kept || load < 1.0, "{load} A");
        let phase_b = [("Ua", "Ub"), ("Ia", "Ib")];
        for (by, names) in [("1*", &phase_b[..]), ("1.01*", &[]), ("1.1*", &[]), ("0.97*", &[])] {
            assert!(rewrite(&new, &own, &|f| f.replace("Ua/", &format!("{by}Ua/")), names) > 0);
            assert!(!angle(), "{load} A: {by} {names:?}");
        }
        assert!(rewrite(&new, &own, &|f| f.to_string(), &[]) == 0);
        assert_eq!(angle(), kept, "{load} A: its own again");
    }
}

/// Writes the settings `t` beside `path` with the formulas of its groups as `formula` has them, over other channels of the file
/// (`names`, the old and the new one); how much is changed.
fn rewrite(path: &Path, t: &fvb_core::recset::SetTree, formula: &dyn Fn(&str) -> String, names: &[(&str, &str)]) -> usize {
    let mut t = t.clone();
    let mut changed = 0;
    let groups = t.sections.get_mut("Oscillogram").unwrap().children.get_mut("ComplexChannels").unwrap();
    for n in groups.children.values_mut().flat_map(|g| g.children.values_mut()) {
        for (key, v) in n.attrs.iter_mut() {
            let new = match key.as_str() {
                "Formula" => formula(v),
                // (The formula names it as before.)
                "File" => names.iter().find(|(old, _)| v == old).map_or(v.clone(), |(_, new)| new.to_string()),
                _ => continue,
            };
            changed += usize::from(new != *v);
            *v = new;
        }
    }
    std::fs::write(path.with_extension("set"), t.to_file_bytes()).unwrap();
    changed
}

/// Of a resistance and a reactance each keeps its own missing samples in a file that can mark them.
#[test]
fn each_part_keeps_its_own_marks() {
    for to in types().filter(|t| t.exists()) {
        let dir = tempfile::tempdir().unwrap();
        let mut cfg = "S,D,1999\r\n2,2A,0D\r\n1,Z R,,,Ohm,0.01,0,0,0,0,1,1,S\r\n2,Z X,,,Ohm,0.01,0,0,0,0,1,1,S\r\n".to_string();
        cfg += "50\r\n1\r\n1000,300\r\n25/03/2024,10:20:30.0\r\n25/03/2024,10:20:30.1\r\nBINARY\r\n1\r\n";
        let missing = |k: usize| (50..90).contains(&k);
        let dat: Vec<u8> = (0..300usize).flat_map(|k| [(k as u32 + 1).to_le_bytes().to_vec(), (k as u32 * 1000).to_le_bytes().to_vec(), (if missing(k) { i16::MIN } else { 1700 + k as i16 }).to_le_bytes().to_vec(), 1000i16.to_le_bytes().to_vec()].concat()).collect();
        let path = dir.path().join("rec.cfg");
        std::fs::write(&path, cfg).unwrap();
        std::fs::write(path.with_extension("dat"), dat).unwrap();
        let mut app = new_app();
        open(&mut app, &path);
        let new = dir.path().join("new.cfg");
        save_as(&mut app, to, &new);
        let d = &again(&new).docs[0];
        for k in 0..300 {
            let (r, x) = (&d.osc.analog[0], &d.osc.analog[1]);
            if to.rev >= 1999 {
                assert_eq!((r.is_missing(k), x.is_missing(k)), (missing(k), false), "{to:?} at {k}");
                assert!((x.samples[k] - 10.0).abs() < 1e-3, "{to:?}");
            } else {
                // Without a mark neither may read as a part of a load.
                assert_eq!((r.samples[k] >= 60.0, x.samples[k] >= 60.0), (missing(k), missing(k)), "{to:?} at {k}: {} {}", r.samples[k], x.samples[k]);
            }
        }
    }
}

/// On a long record the window opens and answers a click without what takes long, and «Далі…» finds it out: what there is
/// more to say is said before the file dialog, and the next «Далі…» goes on. It is all that a short record's window says at once.
#[test]
fn a_long_record_is_told_of_at_the_end() {
    use super::save_window::LONG_ONE;
    use crate::sysdlg::testing;
    let _gate = testing::gate();
    let usual = LONG_ONE.with(|n| n.get());
    let (mut stayed, mut went) = (0, 0);
    for paste in [None, Some(0.05), Some(-40.0)] {
        for (formula, load) in [(VECTORS[0], 0.1), (VECTORS[1], 423.0), ("U*2", 423.0)] {
            for from in [file(1999, DataFormat::Ascii), file(2013, DataFormat::Float32)] {
                let dir = tempfile::tempdir().unwrap();
                let mut app = new_app();
                open(&mut app, &high_voltage(dir.path(), from, load));
                app.append_computed(&[("Z".into(), formula.into())]).unwrap();
                if let Some(offset) = paste {
                    app.docs[0].selection = [crate::app::ChanKey::Analog(1)].into();
                    app.copy_channels_for_merge();
                    app.paste_channels_for_merge();
                    app.docs[0].set_merge_offset(offset);
                }
                let before = (app.docs[0].osc.clone(), app.docs[0].pending.len(), app.docs[0].undo.len());
                let offers = |app: &App| types().filter(|t| app.setfile.window.as_ref().unwrap().offers(*t)).collect::<Vec<_>>();
                app.ask_save_as(0, |_, _, _| {});
                let all = offers(&app);
                app.answer_save_window(&eframe::egui::Context::default(), false);
                for to in all.iter().copied().filter(|t| t.exists()) {
                    let tag = format!("{formula} {load} A {from:?} paste {paste:?} to {to:?}");
                    let how = SaveHow { file: to, complex: ComplexAs::One };
                    let said = notes(&mut app, how);
                    LONG_ONE.with(|n| n.set(0));
                    app.ask_save_as(0, |_, _, _| {});
                    assert_eq!(offers(&app), all, "{tag}: the types");
                    let w = app.setfile.window.as_mut().unwrap();
                    (w.how, w.cff) = (how, false);
                    app.note_save_choice();
                    let first = app.setfile.window.as_ref().unwrap().notes();
                    testing::PROPOSED.take();
                    app.answer_save_window(&eframe::egui::Context::default(), true);
                    if let Some(w) = &app.setfile.window {
                        assert!(w.notes() != first && testing::PROPOSED.take().is_none(), "{tag}: it stays to say more");
                        assert_eq!(w.notes(), said, "{tag}");
                        app.answer_save_window(&eframe::egui::Context::default(), true);
                        stayed += 1;
                    } else {
                        assert_eq!(first, said, "{tag}: it had said all");
                        went += 1;
                    }
                    assert!(app.setfile.window.is_none() && testing::PROPOSED.take().is_some(), "{tag}: the file dialog");
                    while app.sysdlg_busy() {
                        *testing::ANSWER.lock().unwrap() = None;
                        app.poll_sysdlg(&eframe::egui::Context::default());
                    }
                    LONG_ONE.with(|n| n.set(usual));
                    let d = &app.docs[0];
                    assert!(d.pending.len() == before.1 && d.undo.len() == before.2 && d.osc.stamps == before.0.stamps && d.osc.time == before.0.time, "{tag}: the document is as it was");
                }
            }
        }
    }
    assert!(stayed > 0 && went > 0, "{stayed} {went}");
}
