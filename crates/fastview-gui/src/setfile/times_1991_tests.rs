//! A binary record of revision 1991 whose rate is no multiple of the network frequency has its samples where the file's rate
//! puts them (#659): what the settings keep by samples, what is found by a time, and the files and records it goes into.

use super::new_record_tests::again;
use super::own_set_tests::{new_app, open};
use super::{ComplexAs, SaveHow, SaveWindow, Then};
use crate::app::{App, ChanKey, TimeUnit};
use crate::comments::{Comment, CommentKind};
use crate::timeaxis::AxisZero;
use fvb_core::comtrade::{DataFormat, Encoding, FileType};
use std::path::{Path, PathBuf};

const N: usize = 500;
const BINARY_1991: FileType = FileType { rev: 1991, data: DataFormat::Int16 };

/// Half a second at 1000 Hz and 60 Hz, sample `k` of the voltage `k` steps, the trigger 0.3 s after the start.
fn record(dir: &Path, stem: &str, rev: i32) -> PathBuf {
    let (first, more, date, tail) = if rev == 1991 { ("S,D", "", "01/02/24", "") } else { ("S,D,1999", ",1,1,S", "02/01/2024", "1\n") };
    let cfg = format!("{first}\n1,1A,0D\n1,U{stem},A,,V,1,0,0,-32767,32767{more}\n60\n1\n1000,{N}\n{date},10:00:00.000000\n{date},10:00:00.300000\nBINARY\n{tail}");
    let dat: Vec<u8> = (0..N).flat_map(|k| [&(k as u32 + 1).to_le_bytes()[..], &(k as u32 * 1000).to_le_bytes(), &(k as i16).to_le_bytes()].concat()).collect();
    let path = dir.join(format!("{stem}.cfg"));
    std::fs::write(&path, cfg).unwrap();
    std::fs::write(path.with_extension("dat"), dat).unwrap();
    path
}

/// Sample `k` of the record is at `k` ms.
fn assert_ms(app: &App, what: &str) {
    let d = &app.docs[0];
    for (k, t) in d.osc.time.iter().enumerate() {
        assert!((t - k as f64 / 1000.0).abs() < 1e-9, "{what}: sample {k} at {t} s");
    }
}

/// Marks, visors and the scale are kept by the samples, and stay on them; an axis from the trigger finds its sample by the time.
#[test]
fn what_the_settings_keep_stays_on_its_sample() {
    let dir = tempfile::tempdir().unwrap();
    let path = record(dir.path(), "a", 1991);
    let mut app = again(&path);
    {
        let d = &mut app.docs[0];
        d.comments.push(Comment { text: "here".into(), ..Comment::new(CommentKind::Moment { pos: 300 }) });
        (d.main_cursor, d.v_shown[0], d.v1_placed) = (250, true, true);
        d.set.tree.section_mut("View").set_dbl("XScale", 0.5);
        d.add_axis("from the trigger", TimeUnit::Milli, AxisZero::Trigger, true);
        d.set.modified = true;
    }
    assert!(app.save_active());
    let app = again(&path);
    let d = &app.docs[0];
    assert_ms(&app, "opened with its settings");
    assert_eq!((d.comments[0].moment(), d.main_cursor, d.xscale), (Some(300), 250, Some(0.5)));
    let zero = d.axis_origin(&d.axes[0]).expect("the trigger is in the record");
    assert_eq!((zero.sample, zero.us), (300.0, 300_000.0));
    assert_eq!(d.osc.rate_r, 1020.0, "the whole rate the windows go by");
}

/// From 1991 BINARY into every type and back the samples stay where they are.
#[test]
fn the_times_go_through_every_type() {
    for rev in FileType::REVISIONS {
        for data in FileType::DATA {
            let to = FileType { rev, data };
            if !to.exists() {
                continue;
            }
            let dir = tempfile::tempdir().unwrap();
            let mut app = again(&record(dir.path(), "a", 1991));
            let (next, last) = (dir.path().join("next.cfg"), dir.path().join("last.cfg"));
            for (file, path) in [(to, &next), (BINARY_1991, &last)] {
                let what = format!("{to:?} saved as {file:?}");
                assert!(SaveWindow::of(&mut app.docs[0], Encoding::Cp1251, Then::default()).offers(file), "{what}");
                app.save_doc_with(0, path, SaveHow { file, complex: ComplexAs::One }).unwrap();
                assert_ms(&app, &what);
                app = again(path);
                assert_ms(&app, &format!("{what}, opened"));
            }
        }
    }
}

/// Pasted into a record of a later revision, and the other way round, each sample is at its moment, merged and in the file
/// of the merged record too.
#[test]
fn a_paste_and_a_merge_keep_the_moments() {
    for (own, other) in [(1991, 1991), (1991, 1999), (1999, 1991)] {
        let what = format!("{other} into {own}");
        let dir = tempfile::tempdir().unwrap();
        let mut app = new_app();
        open(&mut app, &record(dir.path(), "a", own));
        open(&mut app, &record(dir.path(), "b", other));
        app.active_doc_mut().unwrap().selection = [ChanKey::Analog(0)].into();
        app.copy_channels_for_merge();
        app.close_doc_now(1);
        app.active = Some(0);
        app.active_doc_mut().unwrap().selection.clear();
        app.paste_channels_for_merge();
        let t = &app.docs[0].pending[0].pasted.times;
        assert!(t.len() == N && t[N - 1] == 0.499, "{what}: {}", t[N - 1]);
        app.docs[0].set_merge_offset(0.1);
        app.merge_records();
        let check = |app: &App, what: &str| {
            assert_ms(app, what);
            let (u, v) = (&app.docs[0].osc.analog[0].samples, &app.docs[0].osc.analog[1].samples);
            assert_eq!(u.len(), N + 100, "{what}");
            for k in 0..N {
                assert!(u[k] == k as f64 && (v[k + 100] - k as f64).abs() < 1e-6, "{what}: sample {k}: {} and {}", u[k], v[k + 100]);
            }
        };
        check(&app, &what);
        let to = dir.path().join("new.cfg");
        app.save_doc_with(0, &to, SaveHow { file: BINARY_1991, complex: ComplexAs::One }).unwrap();
        check(&again(&to), &format!("{what}, saved"));
    }
}
