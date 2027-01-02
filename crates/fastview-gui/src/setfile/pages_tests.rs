//! The names and the other texts of a new record are those that were shown, whatever encoding the record was read in and
//! whatever page its names were shown in (#683).

use super::formats_tests::{file, source};
use super::own_set_tests::{new_app, open};
use super::{ComplexAs, SaveHow};
use crate::app::{App, ChanKey};
use fvb_core::comtrade::{self, DataFormat, Encoding, FileType};
use std::path::Path;

const PAGES: [Encoding; 4] = [Encoding::Utf8, Encoding::Cp1251, Encoding::Cp866, Encoding::Koi8r];

/// One of each revision, and one that the channels get scales of their own in.
const TYPES: [FileType; 4] = [file(1991, DataFormat::Int16), file(1999, DataFormat::Ascii), file(2013, DataFormat::Int16), file(1999, DataFormat::Int16)];

fn reads(path: &Path, program: Encoding) -> App {
    let mut app = new_app();
    app.encoding = program;
    open(&mut app, path);
    app
}

fn names(app: &App) -> Vec<String> {
    let o = &app.docs[0].osc;
    // (The file has no blanks at their ends; a channel's are in the settings.)
    [&o.station, &o.device].map(|t| comtrade::field(t)).iter().chain(o.analog.iter().map(|c| &c.id)).chain(o.digital.iter().map(|c| &c.id)).cloned().collect()
}

/// A UTF-8 record whose names «Кодування» shows in another page is saved with the names as they are shown, in every type, and has
/// them in the tab and opened again; so do the channels' settings.
#[test]
fn a_utf8_record_shown_in_another_page_keeps_its_names() {
    let mut failed = Vec::new();
    for cff in [false, true] {
        for page in [Encoding::Cp866, Encoding::Cp1251] {
            for to in TYPES {
                for change in ["", "renamed", "computed"] {
                    let tag = format!("cff {cff}, shown in {page:?}, to {to:?}, {change}");
                    let dir = tempfile::tempdir().unwrap();
                    let mut app = reads(&source(dir.path(), file(2013, DataFormat::Int16), cff, true), Encoding::Cp1251);
                    app.apply_codepage(0, page);
                    match change {
                        "renamed" => app.rename_channel(0, ChanKey::Analog(1), "Струм фази «А»").unwrap(),
                        "computed" => _ = app.append_computed(&[("Сума".into(), "Ua*2".into())]).unwrap(),
                        _ => {}
                    }
                    let d = &mut app.docs[0];
                    (d.chans[2].invert, d.chans[3].adc_counts, d.dig_mut(4).invert) = (true, true, true);
                    d.recompute_signals();
                    let mut shown = names(&app);
                    assert!(page != Encoding::Cp866 || shown.iter().any(|n| n.contains('¦')), "{shown:?}");
                    if change == "computed" {
                        shown.insert(6, "Сума".into());
                    }
                    let target = dir.path().join(if cff && to.rev == 2013 { "new.cff" } else { "new.cfg" });
                    app.save_doc_with(0, &target, SaveHow { file: to, complex: ComplexAs::One }).unwrap();
                    for (app, what) in [(&app, "the tab"), (&reads(&target, Encoding::Cp1251), "opened")] {
                        let d = &app.docs[0];
                        if names(app) != shown {
                            failed.push(format!("{tag}, {what}: {:?} for {shown:?}", names(app)));
                        } else if !(d.chans[2].invert && d.chans[3].adc_counts && d.dig(4).invert) {
                            failed.push(format!("{tag}, {what}: the settings"));
                        }
                    }
                }
            }
        }
    }
    assert!(failed.is_empty(), "{} fail:\n{}", failed.len(), failed.join("\n"));
}

/// A record read in the program's own encoding, whichever, is read back in it with all its texts: the names, the phases, the
/// circuits, the units.
#[test]
fn every_text_goes_back_in_the_encoding_it_was_read_in() {
    let mut failed = Vec::new();
    for read in PAGES {
        for from in [1991, 1999, 2013] {
            for to in TYPES {
                let dir = tempfile::tempdir().unwrap();
                let path = source(dir.path(), file(from, DataFormat::Int16), false, false);
                // (Letters that every page has.)
                let text = comtrade::decode_bytes(&std::fs::read(&path).unwrap(), Encoding::Cp1251).replace('і', "и").replace('є', "е");
                std::fs::write(&path, comtrade::encode_text(&text, read)).unwrap();
                let mut app = reads(&path, read);
                let texts = |app: &App| {
                    let channels = app.docs[0].osc.analog.iter().map(|c| format!("{} {} {} {} {}", c.id, c.phase, c.ccbm, c.raw_unit.replace('В', "V"), c.unit));
                    names(app).into_iter().chain(channels).collect::<Vec<_>>()
                };
                // (A channel with a scale made for it has its unit as the program shows it.)
                let shown = texts(&app);
                assert!(shown[2..].contains(&"Ли A ПЛ V V".to_string()), "{read:?}: {shown:?}");
                let target = dir.path().join("new.cfg");
                app.save_doc_with(0, &target, SaveHow { file: to, complex: ComplexAs::One }).unwrap();
                for (app, what) in [(&app, "the tab"), (&reads(&target, read), "opened")] {
                    if texts(app) != shown {
                        failed.push(format!("{read:?} {from} to {to:?}, {what}: {:?}", texts(app)));
                    }
                }
            }
        }
    }
    assert!(failed.is_empty(), "{} fail:\n{}", failed.len(), failed.join("\n"));
}

/// The first Ukrainian name of a record of 2013 whose bytes would read as UTF-8 there.
#[test]
fn a_new_name_that_would_read_as_utf8_is_read_back() {
    for change in ["renamed", "computed"] {
        let dir = tempfile::tempdir().unwrap();
        let path = source(dir.path(), file(2013, DataFormat::Int16), false, false);
        let mut text = comtrade::decode_bytes(&std::fs::read(&path).unwrap(), Encoding::Cp1251);
        for (a, b) in [("Підстанція", "S"), ("Реєстратор", "D"), ("Вимикач", "Q"), ("Тиск", "P"), (",В,", ",V,"), ("ПЛ", "L"), ("Лі", "L")] {
            text = text.replace(a, b);
        }
        std::fs::write(&path, text).unwrap();
        let mut app = reads(&path, Encoding::Cp1251);
        let at = if change == "renamed" {
            app.rename_channel(0, ChanKey::Analog(1), "Лі").unwrap();
            1
        } else {
            app.append_computed(&[("Лі".into(), "Ua*2".into())]).unwrap();
            4
        };
        let target = dir.path().join("new.cfg");
        let how = SaveHow { file: app.docs[0].osc.file_type(), complex: ComplexAs::One };
        app.save_doc_with(0, &target, how).unwrap();
        for (app, what) in [(&app, "the tab"), (&reads(&target, Encoding::Cp1251), "opened")] {
            assert_eq!(app.docs[0].osc.analog[at].id, "Лі", "{change}, {what}");
        }
        // Another save of it goes on as well.
        app.docs[0].chans[at].invert = true;
        assert!(app.save_active());
        let again = reads(&target, Encoding::Cp1251);
        assert!(again.docs[0].chans[at].invert && again.docs[0].osc.analog[at].id == "Лі", "{change}");
    }
}

/// The byte 0xFF at a name's end is a blank where 866 is shown, and comes off as 0xA0 does in 1251; shown in 1251 it is «я», and
/// the name has every one of them, in a program set to either page and through a save.
#[test]
fn a_blank_of_866_at_a_names_end_is_a_letter_of_1251() {
    for program in [Encoding::Cp1251, Encoding::Cp866] {
        let dir = tempfile::tempdir().unwrap();
        // (By their bytes in 1251.)
        let rec = super::beside_tests::record_of(dir.path(), ["Sя", "Uяя", "Iя", "Dяя"], Encoding::Cp1251);
        let mut app = reads(&rec, program);
        let names = |app: &App| {
            let o = &app.docs[0].osc;
            [o.station.clone(), o.analog[0].id.clone(), o.analog[1].id.clone(), o.digital[0].id.clone()]
        };
        app.apply_codepage(0, Encoding::Cp866);
        assert_eq!(names(&app), ["S", "U", "I", "D"], "{program:?}");
        app.apply_codepage(0, Encoding::Cp1251);
        assert_eq!(names(&app), ["Sя", "Uяя", "Iя", "Dяя"], "{program:?}");
        let to = dir.path().join("new.cfg");
        app.save_doc_to(0, &to).unwrap();
        for app in [&app, &reads(&to, program)] {
            assert_eq!(names(app), ["Sя", "Uяя", "Iя", "Dяя"], "{program:?} after the save");
        }
    }
}
