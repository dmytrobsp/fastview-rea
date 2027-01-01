//! The files beside a record that are not its own (#595, #541),.

use super::new_record_tests::{again, opened};
use crate::app::{App, ChanKey};
use std::path::Path;

const FOREIGN: &[u8] = b"a note of another record";

fn comment_of(path: &Path) -> String {
    again(path).docs[0].hdr_text()
}

/// Copies analog channel 0 and pastes it in front of channel 1: the record gets a summary comment.
fn paste(app: &mut App) {
    app.docs[0].selection = [ChanKey::Analog(0)].into();
    app.copy_channels_for_merge();
    app.docs[0].selection = [ChanKey::Analog(1)].into();
    app.paste_channels_for_merge();
    assert!(!app.docs[0].pending.is_empty());
}

fn save(app: &mut App, path: &Path) {
    app.save_doc_to(0, path).unwrap();
}

/// #595: a `.hdr` left without its `.cfg` is asked about before a record without a comment takes its place, and the new
/// record does not show it.
#[test]
fn a_new_cfg_does_not_show_a_leftover_comment() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = opened(dir.path(), "BINARY", 1999);
    let (out, hdr) = (dir.path().join("out.cfg"), dir.path().join("out.hdr"));
    std::fs::write(&hdr, FOREIGN).unwrap();
    assert!(app.docs[0].replaced_unasked(&out, &out).contains(&hdr), "the question names it");
    save(&mut app, &out);
    assert_eq!(comment_of(&out), "");
    assert_eq!(std::fs::read(&hdr).unwrap(), b"", "emptied after the question");
}

/// With nothing to replace there is no question, and no empty `.hdr` appears.
#[test]
fn no_comment_file_is_made_where_none_was() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = opened(dir.path(), "BINARY", 1999);
    let out = dir.path().join("out.cfg");
    assert!(app.docs[0].replaced_unasked(&out, &out).is_empty());
    save(&mut app, &out);
    assert!(!out.with_extension("hdr").exists());
}

/// #541: a `.cff` written without a comment takes none from a `.hdr` that is there, or that comes later.
#[test]
fn a_cff_written_without_a_comment_keeps_none() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = opened(dir.path(), "FLOAT32", 2013);
    let (cff, hdr) = (dir.path().join("out.cff"), dir.path().join("out.hdr"));
    std::fs::write(&hdr, FOREIGN).unwrap();
    save(&mut app, &cff);
    assert_eq!(comment_of(&cff), "", "a leftover .hdr");
    assert_eq!(std::fs::read(&hdr).unwrap(), FOREIGN, "not touched");
    std::fs::remove_file(&hdr).unwrap();
    paste(&mut app);
    save(&mut app, &dir.path().join("out.cfg"));
    assert!(hdr.exists(), "the paste's summary");
    assert_eq!(comment_of(&cff), "", "the summary is the .cfg's");
}

/// #541: another program's `.cff` without a comment section, which is not rewritten, does not take the comment of a
/// `.cfg` saved beside it; with no `.cfg` there it reads the `.hdr` as before.
#[test]
fn a_records_own_cff_does_not_take_the_comment_of_a_cfg_beside_it() {
    let dir = tempfile::tempdir().unwrap();
    let source = opened(dir.path(), "FLOAT32", 2013);
    let (cff, hdr) = (dir.path().join("own.cff"), dir.path().join("own.hdr"));
    let sections = fvb_core::comtrade::CffSections::default();
    std::fs::write(&cff, fvb_core::comtrade::write_cff(&source.docs[0].osc, &sections, source.docs[0].codepage).unwrap()).unwrap();
    std::fs::write(&hdr, FOREIGN).unwrap();
    assert_eq!(comment_of(&cff), String::from_utf8_lossy(FOREIGN), "no .cfg beside: read as before");
    std::fs::remove_file(&hdr).unwrap();
    let mut app = again(&cff);
    paste(&mut app);
    save(&mut app, &dir.path().join("own.cfg"));
    assert!(hdr.exists(), "the paste's summary");
    assert_eq!(comment_of(&cff), "");
}
