//! The folder tree of the finder and the function tree of «Додати нову формулу» hold the program's focus like every
//! other control (#472): egui's memory shows it, Tab and Shift+Tab reach and leave it, a press gives it, and the keys do
//! what they did.

use super::*;
use crate::dialogs::{caption_h, dlu_size};
use egui::PointerButton::{Primary, Secondary};

const FINDER_TREE: &str = "finder_tree";
const FORMULA_TREE: &str = "af_tree";

fn focus(w: &Win) -> Option<egui::Id> {
    w.ctx.memory(|m| m.focused())
}

fn has_tree(w: &Win, tree: &str) -> bool {
    focus(w) == Some(egui::Id::new(tree))
}

/// The finder on an empty folder of the test's own (never the user's documents).
fn finder(dir: &std::path::Path) -> Win {
    let mut w = Win::new();
    w.app.store.view.insert("FileFinder/Path".into(), dir.to_string_lossy().into_owned());
    w.app.open_finder();
    w.idle(6);
    w
}

fn formula() -> Win {
    let mut w = Win::new();
    w.app.open_formula_dlg();
    w.idle(6);
    w
}

/// A point inside the finder's tree: its template rectangle's upper part, below the rows.
fn finder_tree_point(w: &Win) -> Pos2 {
    let win = w.ctx.memory(|m| m.area_rect(egui::Id::new("fv_finder"))).expect("the finder is shown");
    let client = Pos2::new(win.left() + 1.0, win.top() + 1.0 + caption_h());
    client + dlu_size(12, 57) + Vec2::new(4.0, 200.0)
}

fn click(w: &mut Win, at: Pos2, button: egui::PointerButton) {
    w.press(button, at, at);
}

/// Tab until the tree holds the focus.
fn tab_to(w: &mut Win, tree: &str) {
    for _ in 0..40 {
        if has_tree(w, tree) {
            return;
        }
        w.key(egui::Key::Tab);
    }
    panic!("{tree} not reached by Tab");
}

fn shift_tab(w: &mut Win) {
    w.held = egui::Modifiers::SHIFT;
    w.key(egui::Key::Tab);
    w.held = egui::Modifiers::NONE;
}

/// Tab and Shift+Tab reach the tree and leave it, and it keeps the focus while nothing moves it.
#[test]
fn tab_and_shift_tab_reach_and_leave_each_tree() {
    let dir = tempfile::tempdir().unwrap();
    for (mut w, tree) in [(finder(dir.path()), FINDER_TREE), (formula(), FORMULA_TREE)] {
        tab_to(&mut w, tree);
        w.idle(3);
        assert!(has_tree(&w, tree), "{tree}: it keeps the focus");
        w.key(egui::Key::Tab);
        w.idle(3);
        let next = focus(&w);
        assert!(next.is_some() && !has_tree(&w, tree), "{tree}: Tab leaves it: {next:?}");
        shift_tab(&mut w);
        w.idle(3);
        assert!(has_tree(&w, tree), "{tree}: Shift+Tab comes back");
        shift_tab(&mut w);
        w.idle(3);
        assert!(focus(&w).is_some() && !has_tree(&w, tree), "{tree}: Shift+Tab leaves it");
    }
}

/// The arrows and typed letters move nothing, neither the tree's selection nor the focus; Enter and Escape are the
/// dialog's (the finder's «Відкрити файли» and «Закрити», «OK» and «Скасувати» of add formula).
#[test]
fn the_keys_over_a_focused_tree_do_as_before() {
    use egui::Key::{ArrowDown, ArrowLeft, ArrowRight, ArrowUp, Enter, Escape};
    let dir = tempfile::tempdir().unwrap();
    for last in [Enter, Escape] {
        let mut w = finder(dir.path());
        tab_to(&mut w, FINDER_TREE);
        let selected = w.app.slots.finder.as_ref().unwrap().tree.selected.label();
        for key in [ArrowDown, ArrowUp, ArrowLeft, ArrowRight] {
            w.key(key);
            w.idle(2);
            assert!(has_tree(&w, FINDER_TREE), "{key:?}: the focus stays");
        }
        w.run(vec![egui::Event::Text("d".into())]);
        w.idle(2);
        assert!(has_tree(&w, FINDER_TREE));
        assert_eq!(w.app.slots.finder.as_ref().unwrap().tree.selected.label(), selected);
        w.key(last);
        w.idle(2);
        assert!(w.app.slots.finder.is_none(), "{last:?} closes the finder");
    }
    for last in [Enter, Escape] {
        let mut w = formula();
        tab_to(&mut w, FORMULA_TREE);
        let state = |w: &Win| w.app.slots.formula_dlg.as_ref().map(|st| (st.selected.clone(), st.collapsed.clone()));
        let before = state(&w);
        for key in [ArrowDown, ArrowUp, ArrowLeft, ArrowRight] {
            w.key(key);
            w.idle(2);
            assert!(has_tree(&w, FORMULA_TREE), "{key:?}: the focus stays");
            assert_eq!(state(&w), before, "{key:?} moves nothing");
        }
        w.run(vec![egui::Event::Text("d".into())]);
        w.idle(2);
        assert!(has_tree(&w, FORMULA_TREE));
        assert_eq!(state(&w), before, "no type-ahead");
        let rows = w.app.formula_page.rows.len();
        w.key(last);
        w.idle(2);
        assert!(w.app.slots.formula_dlg.is_none(), "{last:?} closes the dialog");
        assert_eq!(w.app.formula_page.rows.len(), rows + usize::from(last == Enter), "{last:?}: Enter is «OK», Escape «Скасувати»");
    }
}

/// A press of either button inside the tree gives it the focus, which it keeps; a press on another control takes it.
#[test]
fn a_press_gives_a_tree_the_focus() {
    let dir = tempfile::tempdir().unwrap();
    for button in [Primary, Secondary] {
        let mut w = finder(dir.path());
        assert!(!has_tree(&w, FINDER_TREE), "the finder opens without it");
        let at = finder_tree_point(&w);
        click(&mut w, at, button);
        w.idle(3);
        assert!(has_tree(&w, FINDER_TREE), "{button:?} on the tree's blank part");
        // On a row.
        w.key(egui::Key::Tab);
        click(&mut w, at - Vec2::new(0.0, 195.0), button);
        w.idle(3);
        assert!(has_tree(&w, FINDER_TREE), "{button:?} on a row");
        // On the file list, to the tree's right.
        click(&mut w, at + dlu_size(250, 0) - Vec2::new(0.0, 100.0), button);
        w.idle(3);
        assert!(!has_tree(&w, FINDER_TREE), "{button:?} on the list takes it");

        let mut w = formula();
        w.key(egui::Key::Tab);
        assert!(!has_tree(&w, FORMULA_TREE));
        let row = w.app.slots.formula_dlg.as_ref().unwrap().item_rects[1].1.center();
        click(&mut w, row, button);
        w.idle(3);
        assert!(has_tree(&w, FORMULA_TREE), "{button:?} on a function's row");
    }
}

/// The add-formula dialog opens with its tree focused, also when opened again after the focus had left it; the finder
/// opens again without it.
#[test]
fn a_dialog_opened_again_starts_as_the_first_time() {
    let mut w = Win::new();
    for round in 0..2 {
        w.app.open_formula_dlg();
        w.idle(6);
        assert!(has_tree(&w, FORMULA_TREE), "round {round}: the tree starts focused");
        w.key(egui::Key::Tab);
        assert!(!has_tree(&w, FORMULA_TREE));
        w.key(egui::Key::Escape);
        w.idle(6);
        assert!(w.app.slots.formula_dlg.is_none());
    }
    let dir = tempfile::tempdir().unwrap();
    let mut w = finder(dir.path());
    tab_to(&mut w, FINDER_TREE);
    w.key(egui::Key::Escape);
    w.idle(3);
    w.app.open_finder();
    w.idle(6);
    assert!(!has_tree(&w, FINDER_TREE), "the finder opens without it again");
    tab_to(&mut w, FINDER_TREE);
}

/// The add-formula dialog, opened by the quick-analysis sheet's «Додати», takes the focus to its tree; closed by Escape
/// or by «OK», the sheet's button has it again, however it was pressed.
#[test]
fn the_sheet_has_its_focus_back_after_add_formula() {
    for open in ["Space", "Enter", "click"] {
        for close in [egui::Key::Escape, egui::Key::Enter] {
            let at = format!("opened by {open}, closed by {close:?}");
            let mut w = Win::new();
            w.app.dispatch(app::Command::QuickAnalysis);
            w.app.analysis_tab = app::AnalysisTab::Formula;
            w.idle(4);
            // The list, «Завантажити», «Зберегти», «Додати».
            for _ in 0..3 {
                w.key(egui::Key::Tab);
            }
            let button = focus(&w).expect("a button of the sheet has the focus");
            match open {
                "Space" => w.key(egui::Key::Space),
                "Enter" => w.key(egui::Key::Enter),
                _ => {
                    let p = w.ctx.read_response(button).expect("drawn").rect.center();
                    click(&mut w, p, Primary);
                }
            }
            w.idle(6);
            assert!(w.app.slots.formula_dlg.is_some(), "{at}: «Додати» opened the dialog");
            assert!(has_tree(&w, FORMULA_TREE), "{at}: the tree starts focused");
            w.key(close);
            w.idle(6);
            assert!(w.app.slots.formula_dlg.is_none(), "{at}");
            assert_eq!(focus(&w), Some(button), "{at}: the sheet's button has its focus back");
        }
    }
}

/// A message box over a focused tree (a taken name, «OK») takes the focus; closed, the tree has it again.
#[test]
fn a_message_box_gives_the_tree_its_focus_back() {
    let mut w = formula();
    let taken = w.app.active_doc().unwrap().osc.analog[0].id.clone();
    w.app.slots.formula_dlg.as_mut().unwrap().name = taken;
    assert!(has_tree(&w, FORMULA_TREE));
    w.key(egui::Key::Enter);
    w.idle(6);
    assert!(!w.app.slots.formula_dlg.as_ref().expect("still open").alerts.is_empty(), "the name is refused");
    assert!(focus(&w).is_some() && !has_tree(&w, FORMULA_TREE), "the box has the focus");
    w.key(egui::Key::Escape);
    w.idle(6);
    assert!(w.app.slots.formula_dlg.as_ref().expect("still open").alerts.is_empty());
    assert!(has_tree(&w, FORMULA_TREE), "the tree has the focus again");
}
