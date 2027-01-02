//! A save of a long record: its time and the memory it takes (#596).

use super::formats_tests::file;
use super::new_record_tests::again;
use super::own_set_tests::{new_app, open};
use super::save_window::LONG_ONE;
use super::saving::{Point, HOLD};
use super::{About, ComplexAs, SaveHow};
use crate::app::{App, ChanKey, Doc};
use eframe::egui;
use fvb_core::comtrade::{DataFormat, FileType};
use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::mpsc::{channel, Sender};

thread_local! {
    /// A save on this thread is measured: nothing else is to take memory.
    pub static MEASURED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// A BINARY record of 1999 with `analog` channels, voltages and currents by turns, and four discrete ones.
pub(super) fn long_record(dir: &Path, analog: usize, n: u32) -> PathBuf {
    let mut cfg = format!("S,D,1999\n{},{analog}A,4D\n", analog + 4);
    for i in 0..analog {
        let (name, unit) = if i % 2 == 0 { ("U", "V") } else { ("I", "A") };
        cfg += &format!("{},{name}{i},,,{unit},0.01,0,0,-32767,32767,1,1,S\n", i + 1);
    }
    (1..=4).for_each(|k| cfg += &format!("{k},D{k},,,0\n"));
    cfg += &format!("50\n1\n2000,{n}\n01/01/2024,00:00:00.000000\n01/01/2024,00:00:00.000000\nBINARY\n1\n");
    let mut dat = Vec::with_capacity(n as usize * (10 + 2 * analog));
    for k in 0..n {
        dat.extend((k + 1).to_le_bytes());
        dat.extend((k * 500).to_le_bytes());
        for i in 0..analog {
            let x = 9000.0 * (std::f64::consts::TAU * f64::from(k % 40) / 40.0 + i as f64).sin() + f64::from(k % 7);
            dat.extend((x as i16).to_le_bytes());
        }
        dat.extend((u16::from(k > n / 2)).to_le_bytes());
    }
    let path = dir.join("long.cfg");
    std::fs::write(&path, cfg).unwrap();
    std::fs::write(path.with_extension("dat"), dat).unwrap();
    path
}

pub(super) fn long_app(dir: &Path, n: u32) -> App {
    let mut app = new_app();
    open(&mut app, &long_record(dir, 8, n));
    app.append_computed(&[("Sum".into(), "U0+U2".into()), ("Z".into(), "Mod:(U0/I1)[Ohm]".into()), ("P".into(), "Mod:(Pf: (I1, U0))[VA]".into())]).unwrap();
    app
}

/// The bytes the process has of its own now, and the most of them while `f` runs.
#[cfg(windows)]
fn peak(f: impl FnOnce()) -> (usize, usize) {
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
    use windows_sys::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    let now = || unsafe {
        let mut m: PROCESS_MEMORY_COUNTERS = std::mem::zeroed();
        GetProcessMemoryInfo(GetCurrentProcess(), &mut m, std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32);
        m.PagefileUsage
    };
    let (start, most, done) = (now(), AtomicUsize::new(0), AtomicBool::new(false));
    std::thread::scope(|s| {
        s.spawn(|| {
            while !done.load(Relaxed) {
                most.fetch_max(now(), Relaxed);
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
        });
        f();
        done.store(true, Relaxed);
    });
    (start, most.into_inner())
}

/// By hand, alone in its process: a million samples of 8 channels with 3 formulas. Each number is the least of three runs.
#[cfg(windows)]
#[test]
#[ignore = "a measurement: cargo test -p fastview-gui the_memory_and_the_time -- --ignored --nocapture"]
fn the_memory_and_the_time_of_a_long_save() {
    const MB: usize = 1 << 20;
    MEASURED.set(true);
    for (what, to, cff, paste) in [
        ("the record's own type", file(1999, DataFormat::Int16), false, false),
        ("FLOAT32", file(2013, DataFormat::Float32), false, false),
        ("ASCII .cff", file(2013, DataFormat::Ascii), true, false),
        ("a paste, the own type", file(1999, DataFormat::Int16), false, true),
    ] {
        let mut least = [usize::MAX; 3];
        let mut time = f64::INFINITY;
        for _ in 0..3 {
            let dir = tempfile::tempdir().unwrap();
            let mut app = long_app(dir.path(), 1_000_000);
            if paste {
                app.docs[0].selection = [ChanKey::Analog(0)].into();
                app.copy_channels_for_merge();
                app.paste_channels_for_merge();
                app.docs[0].set_merge_offset(-0.1);
            }
            let to_file = dir.path().join(if cff { "new.cff" } else { "new.cfg" });
            let started = std::time::Instant::now();
            let (start, most) = peak(|| app.save_doc_with(0, &to_file, SaveHow { file: to, complex: ComplexAs::One }).unwrap());
            time = time.min(started.elapsed().as_secs_f64());
            for (a, b) in least.iter_mut().zip([start, most, most - start]) {
                *a = (*a).min(b / MB);
            }
        }
        eprintln!("{what}: {} MB before it, {} MB at most, {} MB more; {time:.1} s", least[0], least[1], least[2]);
    }
}

/// Every save of this thread's programs is one of a long record, until it is dropped.
pub(super) struct Long(usize);

pub(super) fn long_ones() -> Long {
    Long(LONG_ONE.replace(0))
}

impl Drop for Long {
    fn drop(&mut self) {
        LONG_ONE.set(self.0);
    }
}

/// Runs the frames until no save is under way.
pub(super) fn settle(app: &mut App) {
    for _ in crate::testkit::patience() {
        app.poll_saving(&egui::Context::default());
        if app.setfile.saving.is_none() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    panic!("the save did not end");
}

/// Starts the save of document 0, held up at `point` until the sender says so; whether it was saved, once it is over.
fn started(app: &mut App, to: &Path, how: SaveHow, point: Option<Point>) -> (Sender<()>, Rc<Cell<Option<bool>>>) {
    let (tx, rx) = channel();
    HOLD.set(point.map(|p| (p, rx)));
    let done = Rc::new(Cell::new(None));
    let seen = done.clone();
    app.start_saving(&egui::Context::default(), 0, to, how, Box::new(move |_, _, ok| seen.set(Some(ok))));
    (tx, done)
}

/// A record with what a save has to do with: formulas, a renamed channel, a paste that waits when `paste`, a history.
fn full(dir: &Path, paste: bool) -> App {
    let mut app = long_app(dir, 2000);
    app.rename_channel(0, ChanKey::Analog(3), "Струм").unwrap();
    app.snapshot_undo();
    let d = &mut app.docs[0];
    (d.chans[1].invert, d.first, d.xscale, d.main_cursor) = (true, 100, Some(0.5), 321);
    d.recompute_signals();
    if paste {
        d.selection = [ChanKey::Analog(0), ChanKey::Digital(1)].into();
        app.copy_channels_for_merge();
        app.paste_channels_for_merge();
        app.docs[0].set_merge_offset(-0.1);
    }
    app.track_settings();
    app
}

fn names(dir: &Path) -> Vec<String> {
    let mut v: Vec<_> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
    v.sort();
    v
}

/// What the user has in the document, as text.
fn state(d: &Doc) -> String {
    let channels: Vec<_> = d.osc.analog.iter().map(|c| (&c.id, c.samples.iter().map(|v| v.to_bits()).fold(0u64, |h, v| h.rotate_left(5) ^ v), c.a, c.b, &c.missing, c.known_phasors().map(|z| z.len()))).collect();
    let computed: Vec<_> = d.computed.iter().map(|c| (&c.name, &c.formula, c.raw.iter().map(|v| v.to_bits()).fold(0u64, |h, v| h.rotate_left(5) ^ v), c.raw.len())).collect();
    format!("{:?}", ((channels, computed, d.osc.file_type(), d.osc.time.len(), d.pending.len(), d.undo.len(), d.redo.len()), (&d.set.tree, d.set.modified, &d.path, &d.selection, d.first, d.xscale, d.main_cursor, d.codepage, d.merge_offset, &d.hdr)))
}

const HOW: [(FileType, &str); 4] = [(file(1999, DataFormat::Int16), "new.cfg"), (file(2013, DataFormat::Float32), "new.cff"), (file(2013, DataFormat::Ascii), "new.cff"), (file(1991, DataFormat::Ascii), "new.cfg")];

/// The save of a long record, on a thread, writes the very files that a short one's does and leaves the same document.
#[test]
fn a_save_on_a_thread_is_the_same_save() {
    for (to, name) in HOW {
        for paste in [false, true] {
            let tag = format!("{to:?} {name} paste {paste}");
            let how = SaveHow { file: to, complex: ComplexAs::One };
            let (here, there) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
            let mut short = full(here.path(), paste);
            short.save_doc_with(0, &here.path().join(name), how).unwrap();
            let mut long = full(there.path(), paste);
            let all = long_ones();
            let (_, done) = started(&mut long, &there.path().join(name), how, None);
            drop(all);
            assert!(long.setfile.prompt.is_some_and(|p| p.about == About::Saving) && done.get().is_none(), "{tag}: under way");
            settle(&mut long);
            assert_eq!((done.get(), long.setfile.prompt), (Some(true), None), "{tag}");
            assert_eq!(names(here.path()), names(there.path()), "{tag}");
            for f in names(here.path()) {
                assert!(std::fs::read(here.path().join(&f)).unwrap() == std::fs::read(there.path().join(&f)).unwrap(), "{tag}: {f}");
            }
            let of = |app: &App, dir: &Path| state(&app.docs[0]).replace(&format!("{:?}", dir.display().to_string()).replace('"', ""), "");
            assert_eq!(of(&long, there.path()), of(&short, here.path()), "{tag}");
        }
    }
}

/// Without a computed or a pasted channel the document stays and its history with it, on a thread too.
#[test]
fn the_history_outlives_a_save_on_a_thread() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = new_app();
    open(&mut app, &long_record(dir.path(), 4, 2000));
    app.rename_channel(0, ChanKey::Analog(1), "Струм").unwrap();
    app.snapshot_undo();
    let rms = app.docs[0].rms.clone();
    let all = long_ones();
    let (_, done) = started(&mut app, &dir.path().join("new.cfg"), SaveHow { file: file(1999, DataFormat::Int16), complex: ComplexAs::One }, None);
    drop(all);
    settle(&mut app);
    let d = &app.docs[0];
    assert_eq!((done.get(), d.undo.len(), d.title().as_str(), d.osc.analog[1].id.as_str()), (Some(true), 2, "new.cfg", "Струм"));
    assert!(d.rms == rms && d.saving.is_none());
    assert_eq!(again(&dir.path().join("new.cfg")).docs[0].osc.analog[1].id, "Струм");
    // The steps work: the rename goes back.
    app.undo();
    app.undo();
    assert_ne!(app.docs[0].osc.analog[1].id, "Струм");
}

/// What is done to the document while its save runs, by whatever way, is not in the file; the save is of the document as it was
/// when it began.
#[test]
fn a_change_meanwhile_does_not_reach_the_file() {
    for paste in [false, true] {
        for point in [Point::Begun, Point::Writing] {
            let how = SaveHow { file: file(1999, DataFormat::Int16), complex: ComplexAs::One };
            let (here, there) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
            let mut short = full(here.path(), paste);
            short.save_doc_with(0, &here.path().join("new.cfg"), how).unwrap();
            let mut long = full(there.path(), paste);
            let all = long_ones();
            let (go_on, _) = started(&mut long, &there.path().join("new.cfg"), how, Some(point));
            drop(all);
            {
                let d = &mut long.docs[0];
                d.osc.analog[0].samples.iter_mut().for_each(|v| *v = 7.0);
                d.osc.time.iter_mut().for_each(|t| *t *= 2.0);
                d.osc.digital[0].samples.clear();
                d.computed[0].raw.iter_mut().for_each(|v| *v = 7.0);
                d.computed[1].formula = "U0".into();
                d.osc.station = "another".into();
                d.set.tree.sections.clear();
                d.pending.clear();
                d.recompute_signals();
            }
            go_on.send(()).unwrap();
            settle(&mut long);
            for e in ["cfg", "dat", "set"] {
                assert!(std::fs::read(here.path().join("new").with_extension(e)).unwrap() == std::fs::read(there.path().join("new").with_extension(e)).unwrap(), "{point:?} paste {paste}: {e}");
            }
        }
    }
}

/// «Скасувати», Esc too, until the files are put in place: the document, the folder and the files there are as before, and the
/// next save goes on. After that the save is finished.
#[test]
fn a_cancelled_save_changes_nothing() {
    for paste in [false, true] {
        for point in [Point::Begun, Point::Writing, Point::Placing, Point::Reading] {
            for there in [false, true] {
                let tag = format!("{point:?} paste {paste} there {there}");
                let how = SaveHow { file: file(2013, DataFormat::Float32), complex: ComplexAs::One };
                let dir = tempfile::tempdir().unwrap();
                let mut app = full(dir.path(), paste);
                let to = dir.path().join("new.cfg");
                if there {
                    ["cfg", "dat", "set"].iter().for_each(|e| std::fs::write(to.with_extension(e), "old").unwrap());
                }
                let before = (state(&app.docs[0]), names(dir.path()));
                let all = long_ones();
                let (go_on, done) = started(&mut app, &to, how, Some(point));
                // The thread has come to the point.
                let writes = |n: &[String]| n.iter().any(|n| n.starts_with(".castor-"));
                if matches!(point, Point::Writing | Point::Placing) {
                    crate::testkit::patience().find(|_| {
                        std::thread::sleep(std::time::Duration::from_millis(1));
                        writes(&names(dir.path())) && (point == Point::Writing || !app.setfile.saving.as_ref().unwrap().can_be_cancelled())
                    });
                } else if point == Point::Reading {
                    crate::testkit::patience().find(|_| to.exists() && std::fs::read(&to).is_ok_and(|b| b != b"old"));
                }
                let (ctx, mut raw) = (egui::Context::default(), egui::RawInput::default());
                raw.events.push(crate::testkit::event::key(egui::Key::Escape));
                let _ = ctx.run(raw, |ctx| app.save_prompt_window(ctx));
                let late = matches!(point, Point::Placing | Point::Reading);
                assert_eq!(app.setfile.saving.is_some(), late, "{tag}");
                let _ = go_on.send(());
                if late {
                    settle(&mut app);
                    assert_eq!(done.get(), Some(true), "{tag}: saved");
                    assert_eq!(app.docs[0].title(), "new.cfg");
                    continue;
                }
                assert_eq!((done.get(), app.setfile.prompt), (Some(false), None), "{tag}");
                // (Its temporary files go with the thread.)
                crate::testkit::patience().find(|_| !writes(&names(dir.path())));
                assert_eq!((state(&app.docs[0]), names(dir.path())), before, "{tag}");
                assert!(!there || std::fs::read(&to).unwrap() == b"old", "{tag}");
                let (_, done) = started(&mut app, &to, how, None);
                settle(&mut app);
                drop(all);
                assert_eq!((done.get(), app.docs[0].title().as_str()), (Some(true), "new.cfg"), "{tag}: the next one");
            }
        }
    }
}

/// A save on a thread that fails says why in a box, and the document is as it was.
#[test]
fn a_failed_save_on_a_thread_is_told() {
    for paste in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let mut app = full(dir.path(), paste);
        let before = state(&app.docs[0]);
        let all = long_ones();
        let (_, done) = started(&mut app, &dir.path().join("no folder/new.cfg"), SaveHow { file: file(1999, DataFormat::Int16), complex: ComplexAs::One }, None);
        drop(all);
        settle(&mut app);
        assert_eq!(done.get(), Some(false));
        assert!(app.dlg.alert().is_some_and(|t| t.contains("new.cfg")), "{:?}", app.dlg.alert());
        assert_eq!(state(&app.docs[0]), before, "paste {paste}");
    }
}

/// The program told to close during a save waits for it: it closes when the record is saved, and stays when it is not.
#[test]
fn closing_the_program_waits_for_the_save() {
    use egui::ViewportCommand::{CancelClose, Close};
    for saved in [true, false] {
        let dir = tempfile::tempdir().unwrap();
        let mut app = full(dir.path(), false);
        let to = dir.path().join(if saved { "new.cfg" } else { "no folder/new.cfg" });
        let all = long_ones();
        let (go_on, done) = started(&mut app, &to, SaveHow { file: file(1999, DataFormat::Int16), complex: ComplexAs::One }, Some(Point::Begun));
        drop(all);
        let ctx = egui::Context::default();
        let mut raw = egui::RawInput::default();
        raw.viewports.entry(egui::ViewportId::ROOT).or_default().events.push(egui::ViewportEvent::Close);
        let said = |out: &egui::FullOutput, c: &egui::ViewportCommand| out.viewport_output.values().any(|v| v.commands.contains(c));
        let out = ctx.run(raw, |ctx| app.handle_exit_request(ctx));
        assert!(said(&out, &CancelClose) && app.setfile.saving.is_some() && done.get().is_none());
        go_on.send(()).unwrap();
        let mut closes = false;
        for _ in crate::testkit::patience() {
            let out = ctx.run(egui::RawInput::default(), |ctx| app.poll_saving(ctx));
            closes |= said(&out, &Close);
            if app.setfile.saving.is_none() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        assert_eq!((done.get(), closes), (Some(saved), saved));
    }
}

/// «Далі…» of a long record can be cancelled too: the window is there again, with what it said.
#[test]
fn looking_into_a_choice_can_be_cancelled() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = full(dir.path(), true);
    let all = long_ones();
    app.ask_save_as(0, |_, _, _| {});
    let w = app.setfile.window.as_mut().unwrap();
    w.how.file = file(2013, DataFormat::Int16);
    app.note_save_choice();
    let before = (state(&app.docs[0]), app.setfile.window.as_ref().unwrap().notes());
    let ctx = egui::Context::default();
    app.answer_save_window(&ctx, true);
    assert!(app.setfile.saving.is_some() && app.setfile.window.is_some());
    let mut raw = egui::RawInput::default();
    raw.events.push(crate::testkit::event::key(egui::Key::Escape));
    // (Before the thread is done or right after it: its word is not waited for.)
    let _ = ctx.run(raw, |ctx| app.cancel_by_key(ctx));
    assert!(app.setfile.saving.is_none() && !app.sysdlg_busy());
    assert!(app.setfile.prompt.is_some_and(|p| p.about == About::File));
    assert_eq!((state(&app.docs[0]), app.setfile.window.as_ref().unwrap().notes()), before);
    drop(all);
}

/// A pass of the whole window with `dropped` let go over it.
fn pass(app: &mut App, ctx: &egui::Context, dropped: &[&Path]) {
    let files = dropped.iter().map(|p| egui::DroppedFile { path: Some(p.to_path_buf()), ..Default::default() }).collect();
    let _ = ctx.run(egui::RawInput { dropped_files: files, ..Default::default() }, |ctx| app.frame_ui(ctx));
}

/// Passes until nothing is saved or opened any more.
fn rest(app: &mut App, ctx: &egui::Context) {
    for _ in crate::testkit::patience() {
        pass(app, ctx, &[]);
        if app.setfile.saving.is_none() && app.loading.is_empty() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    panic!("it did not end");
}

/// What becomes of a save.
#[derive(Debug, Clone, Copy, PartialEq)]
enum End {
    Saved,
    Cancelled,
    Failed,
}

/// The files that come from outside while a save runs, dropped on the window or handed over by a second start, are opened after it,
/// in their order: its target, by either of its files, is then the saved record's tab, and the record there is another one's when
/// the save came to nothing.
#[test]
fn files_that_come_during_a_save_are_opened_after_it() {
    for end in [End::Saved, End::Cancelled, End::Failed] {
        for handed in [false, true] {
            for other_first in [false, true] {
                let tag = format!("{end:?}, handed over {handed}, the other first {other_first}");
                let dir = tempfile::tempdir().unwrap();
                let mut app = full(dir.path(), false);
                let (to, other) = (dir.path().join("t.cfg"), dir.path().join("other.cfg"));
                for p in [&to, &other] {
                    for e in ["cfg", "dat"] {
                        std::fs::copy(dir.path().join("long").with_extension(e), p.with_extension(e)).unwrap();
                    }
                }
                let (send, rx) = channel();
                app.instance = Some(crate::instance::Server { rx });
                let ctx = egui::Context::default();
                let all = long_ones();
                let target = if end == End::Failed { dir.path().join("no folder/t.cfg") } else { to.clone() };
                let how = SaveHow { file: file(1999, DataFormat::Int16), complex: ComplexAs::One };
                let (go_on, done) = started(&mut app, &target, how, Some(Point::Begun));
                drop(all);
                let dat = to.with_extension("dat");
                let mut come: Vec<&Path> = vec![&to, &dat];
                come.insert(if other_first { 0 } else { 2 }, &other);
                for p in come {
                    if handed {
                        send.send(p.to_path_buf()).unwrap();
                    }
                    pass(&mut app, &ctx, if handed { &[] } else { std::slice::from_ref(&p) });
                    assert!(app.loading.is_empty() && app.docs.len() == 1 && app.setfile.saving.is_some(), "{tag}: {p:?} waits");
                }
                if end == End::Cancelled {
                    let mut raw = egui::RawInput::default();
                    raw.events.push(crate::testkit::event::key(egui::Key::Escape));
                    let _ = ctx.run(raw, |ctx| app.frame_ui(ctx));
                }
                let _ = go_on.send(());
                rest(&mut app, &ctx);
                assert_eq!(done.get(), Some(end == End::Saved), "{tag}");
                let mut titles: Vec<String> = app.docs.iter().map(|d| d.title()).collect();
                titles.sort();
                assert_eq!(titles, if end == End::Saved { vec!["other.cfg", "t.cfg"] } else { vec!["long.cfg", "other.cfg", "t.cfg"] }, "{tag}");
                let t = app.docs.iter().position(|d| d.title() == "t.cfg").unwrap();
                assert_eq!(app.docs[t].osc.analog.iter().any(|c| c.id == "Струм"), end == End::Saved, "{tag}: the record there");
                // The saved record's settings are its own after a save from its tab.
                assert!(app.save_settings(t).is_ok(), "{tag}");
                assert_eq!(again(&to).docs[0].chans[1].invert, end == End::Saved, "{tag}");
            }
        }
    }
}

/// The tabs while a save runs and after it, the saved record in front or behind, in two tab groups (#647): its tab keeps its
/// name, its dot and its place until the record is saved, then it has the new name and no dot, without an input; the active
/// record stays. Ctrl+Tab, a ✕ and a click on a tab wait, in the very first pass too, before the save's window is drawn. A
/// file that came meanwhile is in front after the save: one that is open already in its own tab and group.
#[test]
fn the_tabs_stand_as_they_are_during_and_after_a_save() {
    use crate::testkit::event;
    use egui::{Event, Key, Modifiers, PointerButton::Primary, RawInput, Rect, Vec2};
    let step = |app: &mut App, ctx: &egui::Context, events: Vec<Event>| {
        let screen = Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(1320.0, 860.0));
        let out = ctx.run(RawInput { screen_rect: Some(screen), events, ..Default::default() }, |ctx| app.frame_ui(ctx));
        out.viewport_output[&egui::ViewportId::ROOT].repaint_delay.is_zero()
    };
    let click = |at: egui::Pos2| vec![Event::PointerMoved(at), event::button(at, Primary, true), event::button(at, Primary, false)];
    let tab = || vec![event::key_mod(Key::Tab, Modifiers::CTRL)];
    for end in [End::Saved, End::Cancelled, End::Failed] {
        for front in [0usize, 1, 2] {
            for first in ["Ctrl+Tab", "a ✕", "its ✕"] {
                for held in [None, Some("b"), Some("c")] {
                    let tag = format!("{end:?}, {front} in front, {first} first, {held:?} came");
                    let dir = tempfile::tempdir().unwrap();
                    // (With a paste that waits: the new record takes the document's place.)
                    let mut app = full(dir.path(), true);
                    for name in ["a", "b", "c"] {
                        for e in ["cfg", "dat"] {
                            std::fs::copy(dir.path().join("long").with_extension(e), dir.path().join(name).with_extension(e)).unwrap();
                        }
                    }
                    open(&mut app, &dir.path().join("a.cfg"));
                    open(&mut app, &dir.path().join("b.cfg"));
                    app.docs[2].mdi_group = 1;
                    app.docs[0].set.modified = true;
                    for p in [crate::app::Pane::Circle, crate::app::Pane::Differential, crate::app::Pane::Vector, crate::app::Pane::Frequency] {
                        if app.pane_checked(p) {
                            app.dispatch(crate::app::Command::TogglePane(p));
                        }
                    }
                    app.active = Some(front);
                    let ctx = egui::Context::default();
                    for _ in 0..4 {
                        step(&mut app, &ctx, vec![]);
                    }
                    let tabs = |app: &App| app.docs.iter().map(|d| (d.serial, d.mdi_group, d.title())).collect::<Vec<_>>();
                    let (before, saved, dots) = (tabs(&app), app.docs[0].serial, app.geo.dotted.clone());
                    assert!(dots.contains(&saved), "{tag}");
                    let cross = |app: &App, serial: u64| app.geo.tab_crosses.iter().find(|c| c.0 == serial).expect("a ✕").1.center();
                    let (its, other) = (cross(&app, saved), cross(&app, app.docs[1].serial));

                    let all = long_ones();
                    let target = if end == End::Failed { dir.path().join("no folder/new.cfg") } else { dir.path().join("new.cfg") };
                    let how = SaveHow { file: file(1999, DataFormat::Int16), complex: ComplexAs::One };
                    let (go_on, done) = started(&mut app, &target, how, Some(Point::Begun));
                    drop(all);
                    let name = app.docs[1].serial;
                    for events in [if first == "Ctrl+Tab" { tab() } else { click(if first == "a ✕" { other } else { its }) }, vec![], tab(), click(other), click(its), click(other - Vec2::new(40.0, 0.0)), vec![]] {
                        step(&mut app, &ctx, events);
                        assert!(app.setfile.saving.is_some(), "{tag}: the save goes on");
                        assert_eq!((tabs(&app), app.active, &app.geo.dotted), (before.clone(), Some(front), &dots), "{tag}: during it");
                    }
                    if let Some(name) = held {
                        app.load_comtrade_path(&dir.path().join(name).with_extension("cfg"));
                    }
                    if end == End::Cancelled {
                        step(&mut app, &ctx, vec![event::key(Key::Escape)]);
                    }
                    let _ = go_on.send(());
                    for _ in crate::testkit::patience() {
                        let again = step(&mut app, &ctx, vec![]);
                        if app.setfile.saving.is_none() {
                            assert!(again || end == End::Cancelled, "{tag}: another pass is asked for");
                            break;
                        }
                        std::thread::sleep(std::time::Duration::from_millis(1));
                    }
                    for _ in crate::testkit::patience() {
                        step(&mut app, &ctx, vec![]);
                        if app.loading.is_empty() {
                            break;
                        }
                        std::thread::sleep(std::time::Duration::from_millis(1));
                    }
                    step(&mut app, &ctx, vec![]);
                    step(&mut app, &ctx, vec![]);
                    assert_eq!(done.get(), Some(end == End::Saved), "{tag}");
                    let mut want = before.clone();
                    if end == End::Saved {
                        want[0].2 = "new.cfg".into();
                    }
                    let now = tabs(&app);
                    assert_eq!(now[..3], want[..], "{tag}: the same tabs in their places");
                    assert_eq!(app.geo.dotted.contains(&saved), end != End::Saved, "{tag}: its dot");
                    let active = match held {
                        None => front,
                        Some("b") => 2,
                        Some(_) => {
                            assert_eq!((now.len(), now[3].1, now[3].2.as_str()), (4, want[front].1, "c.cfg"), "{tag}: in the group of the active one");
                            3
                        }
                    };
                    assert_eq!(app.active, Some(active), "{tag}: the active record");
                    assert_eq!(app.docs[1].serial, name);
                }
            }
        }
    }
}

/// The merge bar goes when the paste it is for is in the saved record, whatever tab is in front; not while another document has a
/// paste that waits.
#[test]
fn the_merge_bar_goes_with_the_paste_of_a_tab_behind() {
    for waits in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let mut app = full(dir.path(), true);
        let other = dir.path().join("other.cfg");
        for e in ["cfg", "dat"] {
            std::fs::copy(dir.path().join("long").with_extension(e), other.with_extension(e)).unwrap();
        }
        open(&mut app, &other);
        if waits {
            app.active = Some(1);
            app.docs[1].selection = [ChanKey::Analog(0)].into();
            app.copy_channels_for_merge();
            app.paste_channels_for_merge();
        }
        assert!(app.merge.is_some() && !app.docs[0].pending.is_empty());
        let all = long_ones();
        let (_, done) = started(&mut app, &dir.path().join("new.cfg"), SaveHow { file: file(1999, DataFormat::Int16), complex: ComplexAs::One }, None);
        drop(all);
        app.active = Some(1);
        settle(&mut app);
        assert_eq!((done.get(), app.merge.is_some()), (Some(true), waits));
    }
}

/// The discrete channels count for a long record too: they are written and read with the others.
#[test]
fn discrete_channels_make_a_record_long() {
    let dir = tempfile::tempdir().unwrap();
    let app = long_app(dir.path(), 2000);
    let d = &app.docs[0];
    assert_eq!((d.osc.analog.len(), d.computed.len(), d.osc.digital.len()), (8, 3, 4));
    let _all = long_ones();
    for (most, long) in [(2000 * 15, false), (2000 * 15 - 1, true)] {
        LONG_ONE.set(most);
        assert_eq!(d.is_long(), long, "{most}");
    }
}
