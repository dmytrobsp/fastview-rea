//! A number typed in a field of the frequency diagram and not applied yet: whose it is when another record becomes the active
//! one, and what a save, a close and a hidden pane do with it. (A characteristic's parameter: `pane_grid`.)

use super::*;
use crate::diagwin::frequency::field_id;
use egui::PointerButton::Primary;
use fvb_core::recset::{read_frequency_chart, SetNode, SetTree};

const F: PaneId = PaneId::FREQUENCY;

/// The frequency diagram `p` in front over `records` demo records, the first one active, all unmodified.
fn over(records: usize, p: PaneId) -> Win {
    let mut w = Win::new();
    for _ in 1..records {
        w.app.dispatch(app::Command::Demo);
        w.idle(3);
    }
    if p != F {
        assert_eq!(w.app.add_copy(p.kind), p);
    }
    w.app.dispatch(app::Command::ActivatePane(p));
    w.app.dispatch(app::Command::ActivateDoc(0));
    w.idle(3);
    w.app.docs.iter_mut().for_each(|d| d.set.modified = false);
    w
}

/// `text` typed in field `k` of `p` (0 «Періодів», 1 «Гармонік») in place of its number; the edit stays open.
fn type_in(w: &mut Win, p: PaneId, k: usize, text: &str) {
    let id = field_id(w.app.insts[p].uid, w.app.active_doc().map(|d| d.serial), k);
    let at = w.ctx.read_response(id).expect("the field drawn").rect.center();
    w.press(Primary, at, at);
    w.run(vec![event::key_mod(egui::Key::A, egui::Modifiers::COMMAND)]);
    w.run(vec![egui::Event::Text(text.into())]);
    assert!(w.ctx.memory(|m| m.has_focus(id)));
}

/// (Periods, harmonics) in a settings section.
fn chart(sec: Option<&SetNode>) -> (i32, i32) {
    let c = read_frequency_chart(sec, 1e6, 50.0);
    (c.num_periods, c.num_harmonics)
}

fn saved(w: &Win, doc: usize) -> (i32, i32) {
    chart(w.app.docs[doc].set.tree.section("Frequency Chart"))
}

fn shown(w: &Win, p: PaneId) -> (usize, usize) {
    (w.app.opts(p).freq_periods, w.app.opts(p).freq_harmonics)
}

/// Another record becomes the active one: by a command, by a click on its tab in one pass, by Ctrl+Tab, by a load that is over (which
/// the pass sees after it has drawn the diagrams). The number is the first record's, which is modified; the second is not
/// touched. A number the field does not take changes nothing.
#[test]
fn a_typed_number_stays_with_its_record() {
    for how in ["command", "tab", "keys", "loaded"] {
        for (k, text, want) in [(0, "3", (3, 10)), (1, "7", (1, 7)), (0, "0", (1, 10))] {
            let mut w = over(if how == "loaded" { 1 } else { 2 }, F);
            type_in(&mut w, F, k, text);
            assert_eq!((shown(&w, F), w.app.docs[0].set.modified), ((1, 10), false), "only typed");
            match how {
                "command" => w.app.dispatch(app::Command::ActivateDoc(1)),
                "keys" => {
                    w.run(vec![event::key_mod(egui::Key::Tab, egui::Modifiers::CTRL)]);
                }
                "tab" => {
                    let at = w.app.geo.doc_tab_rects[1].center();
                    w.run(vec![egui::Event::PointerMoved(at)]);
                    w.run(vec![event::primary(at, true), event::primary(at, false)]);
                }
                _ => {
                    let doc = app::Doc::new(w.app.docs[0].osc.clone(), "loaded".into());
                    w.app.test_hold_loading().send(Ok(Box::new(doc))).unwrap();
                }
            }
            w.idle(3);
            let what = format!("{how}: {text}");
            assert_eq!(w.app.active, Some(1), "{what}");
            assert_eq!((saved(&w, 0), w.app.docs[0].set.modified), (want, want != (1, 10)), "{what}");
            assert_eq!((shown(&w, F), saved(&w, 1), w.app.docs[1].set.modified), ((1, 10), (1, 10), false), "{what}: the second record");
            w.app.dispatch(app::Command::ActivateDoc(0));
            w.idle(3);
            assert_eq!(shown(&w, F), (want.0 as usize, want.1 as usize), "{what}: back");
        }
    }
}

/// The diagram hidden, by another tab in front of it or closed, with the record the same and with another one at once: the
/// number goes into the record it was typed for, and the diagram has it when it is back.
#[test]
fn a_typed_number_is_kept_when_the_diagram_is_hidden() {
    for closed in [false, true] {
        for switched in [false, true] {
            let mut w = over(2, F);
            w.app.dock.docks[F].spot = docking::Spot::Tab(PaneId::VECTOR);
            w.idle(3);
            type_in(&mut w, F, 0, "3");
            if closed {
                w.app.close_pane(F);
            } else {
                w.app.dispatch(app::Command::ActivatePane(PaneId::VECTOR));
            }
            if switched {
                w.app.dispatch(app::Command::ActivateDoc(1));
            }
            w.idle(3);
            let what = format!("closed {closed}, switched {switched}");
            assert!(w.app.geo.pane_canvas.iter().all(|(p, _)| *p != F), "{what}: not drawn");
            assert_eq!((saved(&w, 0), w.app.docs[0].set.modified), ((3, 10), true), "{what}");
            assert_eq!((saved(&w, 1), w.app.docs[1].set.modified), ((1, 10), false), "{what}: the second record");
            w.app.dispatch(app::Command::ActivateDoc(0));
            w.app.dispatch(app::Command::ActivatePane(F));
            w.idle(3);
            assert_eq!(shown(&w, F), (3, 10), "{what}: back");
        }
    }
}

/// A second diagram's numbers are its own: applied to it, no record touched.
#[test]
fn a_typed_number_of_a_second_diagram_is_its_own() {
    let p = PaneId { n: 1, ..F };
    let mut w = over(2, p);
    type_in(&mut w, p, 0, "3");
    w.app.dispatch(app::Command::ActivateDoc(1));
    w.idle(3);
    assert_eq!((shown(&w, p), shown(&w, F)), ((3, 10), (1, 10)));
    assert!(w.app.docs.iter().all(|d| !d.set.modified));
}

/// A save while a number is being typed has it, and the typing goes on: Enter later changes nothing more. A close asks.
#[test]
fn a_save_and_a_close_take_a_typed_number() {
    let dir = std::env::temp_dir().join(format!("fv_open_edits_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let cfg = dir.join("rec.cfg");
    let mut w = over(1, F);
    w.app.save_doc_to(0, &cfg).unwrap();
    type_in(&mut w, F, 0, "3");
    w.app.dispatch(app::Command::Save);
    let mut t = SetTree::default();
    assert!(t.load_path(&dir.join("rec.set")));
    assert_eq!(chart(t.section("Frequency Chart")), (3, 10), "in the file");
    w.idle(2);
    w.key(egui::Key::Enter);
    w.idle(2);
    assert_eq!((shown(&w, F), w.app.docs[0].set.modified), ((3, 10), false), "nothing left to save");
    // Closed by a key or a command: the question comes.
    type_in(&mut w, F, 1, "7");
    w.app.dispatch(app::Command::CloseDoc(0));
    assert!(w.app.setfile.prompt.is_some() && w.app.docs.len() == 1, "the close asks");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The program's own close asks for a number still typed.
#[test]
fn leaving_the_program_asks_for_a_typed_number() {
    let mut w = over(1, F);
    type_in(&mut w, F, 0, "3");
    let mut raw = next_input(&w.ctx, w.size, vec![]);
    raw.viewports.entry(egui::ViewportId::ROOT).or_default().events.push(egui::ViewportEvent::Close);
    let ctx = w.ctx.clone();
    let _ = ctx.run(raw, |ctx| w.app.frame_ui(ctx));
    assert!(w.app.setfile.prompt.is_some_and(|p| p.exit));
}
