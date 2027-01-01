//! Ctrl+Tab and Ctrl+Shift+Tab: the next and the previous record (#647).

use super::*;
use app::{Command, CopyFocus};
use egui::PointerButton::Primary;

const NEXT: egui::Modifiers = egui::Modifiers::CTRL;
const BACK: egui::Modifiers = egui::Modifiers { shift: true, ..egui::Modifiers::CTRL };

/// `n` demo records, the first one active.
fn records(n: usize) -> Win {
    let mut w = Win::new();
    for _ in 1..n {
        w.app.dispatch(Command::Demo);
    }
    w.app.dispatch(Command::ActivateDoc(0));
    w.idle(3);
    w
}

/// Ctrl+Tab (or with Shift) pressed and let go.
fn step(w: &mut Win, mods: egui::Modifiers) {
    w.run(vec![event::key_mod(egui::Key::Tab, mods)]);
    w.run(vec![egui::Event::Key { key: egui::Key::Tab, physical_key: None, pressed: false, repeat: false, modifiers: mods }]);
    w.idle(1);
}

fn active(w: &Win) -> u64 {
    w.app.active_doc().expect("an active record").serial
}

/// The records come in the order of their tabs, a tab group after the other, round at both ends; the group of the one that
/// comes shows it.
#[test]
fn ctrl_tab_goes_through_the_tabs_of_all_groups() {
    let mut w = records(4);
    // The second record into a group of its own after the others: the tabs are 1 3 4 | 2.
    w.app.new_group_after(1, 0, true);
    let first = w.app.docs.iter().position(|d| d.serial == 1).unwrap();
    w.app.dispatch(Command::ActivateDoc(first));
    w.idle(3);
    let mut seen = Vec::new();
    for _ in 0..5 {
        step(&mut w, NEXT);
        seen.push(active(&w));
        let d = w.app.active.unwrap();
        assert_eq!(w.app.group_front(w.app.docs[d].mdi_group), Some(d));
    }
    assert_eq!(seen, [3, 4, 2, 1, 3]);
    let back: Vec<u64> = (0..4).map(|_| { step(&mut w, BACK); active(&w) }).collect();
    assert_eq!(back, [1, 2, 4, 3]);
    // Two presses in one pass are two records.
    w.run(vec![event::key_mod(egui::Key::Tab, NEXT), event::key_mod(egui::Key::Tab, NEXT)]);
    w.idle(1);
    assert_eq!(active(&w), 2);
    // Alt or no Ctrl: another key.
    for mods in [egui::Modifiers::NONE, egui::Modifiers::SHIFT, egui::Modifiers { alt: true, ..egui::Modifiers::CTRL }] {
        step(&mut w, mods);
        assert_eq!(active(&w), 2, "{mods:?}");
    }
}

/// The view of the record that comes has the keyboard, wherever it was: on a diagram, in a field of one, on the ▾ button. The
/// next arrow moves its visor.
#[test]
fn the_view_has_the_keyboard_after_ctrl_tab() {
    for before in ["view", "diagram", "field", "list button"] {
        let mut w = records(2);
        for d in w.app.docs.iter_mut() {
            (d.xscale, d.first, d.main_cursor, d.v_shown, d.v1_placed) = (Some(1.0), 0, 5, [true, false, false], true);
        }
        w.idle(2);
        let at = match before {
            "diagram" => Some(w.app.geo.pane_canvas.iter().find(|(p, _)| *p == PaneId::VECTOR).expect("the vector diagram").1.center()),
            "field" => {
                w.app.dispatch(Command::ActivatePane(PaneId::FREQUENCY));
                w.idle(2);
                let id = crate::diagwin::frequency::field_id(w.app.insts[PaneId::FREQUENCY].uid, Some(active(&w)), 0);
                Some(w.ctx.read_response(id).expect("the field").rect.center())
            }
            "list button" => Some(w.app.geo.list_buttons[0].center()),
            _ => None,
        };
        if let Some(at) = at {
            w.press(Primary, at, at);
        }
        if before == "list button" {
            w.key(egui::Key::Escape);
        }
        step(&mut w, NEXT);
        assert_eq!((active(&w), w.app.chrome.copy_focus), (2, CopyFocus::View), "{before}");
        assert_eq!(w.ctx.memory(|m| m.focused()), None, "{before}: no control has it");
        w.key(egui::Key::ArrowRight);
        assert_eq!(w.app.docs.iter().map(|d| d.main_cursor).collect::<Vec<_>>(), [5, 6], "{before}");
    }
}

/// A text typed in the view goes to the record it was typed for, as with a click on another tab: no tab character comes into
/// it, and the other record is untouched.
#[test]
fn a_name_being_typed_stays_with_its_record() {
    let mut w = records(2);
    w.app.docs.iter_mut().for_each(|d| d.set.modified = false);
    let other = w.app.docs[1].osc.analog[0].id.clone();
    let (_, client) = w.app.geo.view_rects.expect("the view");
    let at = Pos2::new(client.left() + 22.0, client.top() + laneheader::metrics().top + laneheader::metrics().row / 2.0);
    w.press(Primary, at, at);
    w.run(vec![event::primary(at, true)]);
    w.run(vec![event::primary(at, false)]);
    w.idle(2);
    assert!(w.app.drags.rename_edit.is_some(), "the rename is open");
    w.run(vec![egui::Event::Text("Qz".into())]);
    step(&mut w, NEXT);
    w.idle(3);
    assert_eq!((active(&w), w.app.drags.rename_edit.is_none()), (2, true));
    assert_eq!((w.app.docs[0].osc.analog[0].id.as_str(), &w.app.docs[1].osc.analog[0].id), ("Qz", &other));
    assert_eq!((w.app.docs[0].set.modified, w.app.docs[1].set.modified), (true, false));
}

/// Nothing under a dialog, with a menu or a list open, in the middle of a drag, over the print preview; what is open stays
/// open, and the focus where it is.
#[test]
fn ctrl_tab_waits_for_a_dialog_a_menu_and_a_drag() {
    let plot = |w: &Win| w.app.geo.view_rects.expect("the view").1.center();
    let mut w = records(2);
    w.app.dispatch(Command::Settings);
    w.idle(2);
    step(&mut w, NEXT);
    assert!(active(&w) == 1 && w.app.slots.modal_up, "a dialog");

    let mut w = records(2);
    let at = w.app.geo.list_buttons[0].center();
    w.press(Primary, at, at);
    let focus = w.ctx.memory(|m| m.focused());
    step(&mut w, NEXT);
    assert!(active(&w) == 1 && w.app.mdi.doc_list_open, "the list of records");
    assert!(focus.is_some() && w.ctx.memory(|m| m.focused()) == focus, "its button keeps the focus");

    let mut w = records(2);
    let caption = w.under_caption(PaneId::FREQUENCY);
    let at = Pos2::new(caption.left() + 80.0, caption.top() - 10.0);
    w.press(egui::PointerButton::Secondary, at, at);
    step(&mut w, NEXT);
    assert!(active(&w) == 1 && w.app.dock.pane_menu.is_some(), "a diagram's menu");

    let mut w = records(2);
    let name = w.app.geo.view_rects.expect("the view").0.left_top() + Vec2::new(22.0, 30.0);
    w.press(egui::PointerButton::Secondary, name, name);
    assert!(w.app.lane_menu.is_some());
    step(&mut w, NEXT);
    assert!(active(&w) == 1 && w.app.lane_menu.is_some(), "the channels' menu");

    let mut w = records(2);
    let file = Pos2::new(60.0, 100.0);
    w.press(Primary, file, file);
    assert!(w.app.ribbon_menu_open(&w.ctx), "the program's menu");
    step(&mut w, NEXT);
    assert!(active(&w) == 1 && w.app.ribbon_menu_open(&w.ctx), "the program's menu");

    let mut w = records(2);
    let at = plot(&w);
    w.run(vec![egui::Event::PointerMoved(at)]);
    w.run(vec![event::primary(at, true)]);
    step(&mut w, NEXT);
    assert_eq!(active(&w), 1, "a button held");
    w.run(vec![event::primary(at, false)]);
    w.idle(1);
    step(&mut w, NEXT);
    assert_eq!(active(&w), 2, "and let go");

    let mut w = records(2);
    w.app.dispatch(Command::PrintPreview);
    w.idle(2);
    step(&mut w, NEXT);
    assert!(active(&w) == 1 && w.app.print.preview.is_some(), "the print preview");
}

/// With one record there is nowhere to go: a field keeps the focus and what is typed in it. With none nothing happens.
#[test]
fn with_one_record_ctrl_tab_does_nothing() {
    let mut w = records(1);
    w.app.dispatch(Command::ActivatePane(PaneId::FREQUENCY));
    w.idle(2);
    let id = crate::diagwin::frequency::field_id(w.app.insts[PaneId::FREQUENCY].uid, Some(1), 0);
    let at = w.ctx.read_response(id).expect("the field").rect.center();
    w.press(Primary, at, at);
    let shown = |w: &Win| w.app.insts[PaneId::FREQUENCY].freq_edit.clone().map(|e| format!("{e:?}"));
    w.run(vec![egui::Event::Text("3".into())]);
    let edit = shown(&w);
    for mods in [NEXT, BACK] {
        step(&mut w, mods);
        assert_eq!((active(&w), w.ctx.memory(|m| m.focused()), shown(&w)), (1, Some(id), edit.clone()), "{mods:?}");
    }
    w.app.close_doc_now(0);
    w.idle(2);
    step(&mut w, NEXT);
    assert!(w.app.docs.is_empty());
}
