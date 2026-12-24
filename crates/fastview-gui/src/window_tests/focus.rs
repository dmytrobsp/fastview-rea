//! Which window has the focus (the keys and «Copy»): presses, closing a pane, a dialog or a document.

use super::*;

/// A press on the strip button gives the pane the focus (clicked out,
/// the pointer over the view 4.5 s, still out); the
/// focus leaves a pane that hides — pinned to its edge and back in its
/// strip it slides back as soon as the pointer is away.
#[test]
fn a_pane_clicked_out_holds_the_focus_until_it_hides() {
    use crate::app::PaneId;
    let mut w = Win::new();
    w.app.dock.docks[PaneId::VECTOR].pin();
    w.idle(2);
    let on = w.app.geo.strip_hits[PaneId::VECTOR].buttons[0].center();
    let away = w.app.geo.view_rects.expect("the view").0.left_top() + Vec2::new(40.0, 40.0);
    let ev = |at, pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
    w.run(vec![egui::Event::PointerMoved(on), ev(on, true), ev(on, false)]);
    w.idle(2);
    assert!(w.app.dock.docks[PaneId::VECTOR].out, "the click slid it out at once");
    w.run(vec![egui::Event::PointerMoved(away)]);
    w.idle(90);
    assert!(w.app.dock.docks[PaneId::VECTOR].out, "the focus in the pane keeps it out");
    // Pinned to its edge and back: hidden, the focus is gone.
    w.app.dock.docks[PaneId::VECTOR].pin();
    w.idle(2);
    w.app.dock.docks[PaneId::VECTOR].pin();
    w.idle(2);
    assert_eq!(w.app.chrome.copy_focus, app::CopyFocus::View, "the focus left the hidden pane");
    w.run(vec![egui::Event::PointerMoved(on)]);
    w.idle(30);
    assert!(w.app.dock.docks[PaneId::VECTOR].out, "the hover slid it out");
    w.run(vec![egui::Event::PointerMoved(away)]);
    w.idle(30);
    assert!(!w.app.dock.docks[PaneId::VECTOR].out, "no focus: away, it slid back");
}

/// A press on a pane's caption gives that pane the focus: the slid-out
/// pane's own holds it out; another pane's
/// takes the focus, and the slid-out pane slides back.
#[test]
fn a_caption_press_gives_its_pane_the_focus() {
    use docking::{Edge, Spot};
    let mut w = Win::new();
    // The frequency diagram on the left edge, clear of the slid-out vector pane.
    w.app.dock.docks[PaneId::FREQUENCY].spot = Spot::Edge { edge: Edge::Left, outer: true };
    w.app.dock.docks[PaneId::VECTOR].pin();
    w.idle(3);
    let away = w.app.geo.view_rects.expect("the view").0.center();
    let canvas = |w: &Win, p: app::PaneId| w.app.geo.pane_canvas.iter().rev().find(|(q, _)| *q == p).map(|(_, r)| *r);
    let press = |w: &mut Win, at: Pos2, button| {
        let ev = |pressed| egui::Event::PointerButton { pos: at, button, pressed, modifiers: Default::default() };
        w.run(vec![egui::Event::PointerMoved(at)]);
        w.run(vec![ev(true)]);
        w.run(vec![ev(false)]);
    };
    let freq = canvas(&w, app::PaneId::FREQUENCY).expect("the frequency diagram docked");
    for button in [egui::PointerButton::Primary, egui::PointerButton::Secondary] {
        w.run(vec![egui::Event::PointerMoved(w.app.geo.strip_hits[PaneId::VECTOR].buttons[0].center())]);
        w.idle(30);
        let v = canvas(&w, app::PaneId::VECTOR).expect("the slid-out vector diagram");
        assert!(w.app.geo.dock_areas.at(PaneId::VECTOR).is_some_and(|a| !a.contains(away) && !a.contains(freq.center())), "away and the frequency diagram clear of the pane");
        press(&mut w, Pos2::new(v.left() + 60.0, v.top() - 10.0), button);
        w.run(vec![egui::Event::Key { key: egui::Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() }]);
        w.run(vec![egui::Event::PointerMoved(away)]);
        w.idle(60);
        assert!(w.app.dock.docks[PaneId::VECTOR].out, "{button:?}: its caption pressed, it stays out");
        // The frequency diagram's caption: the focus goes there.
        press(&mut w, Pos2::new(freq.left() + 60.0, freq.top() - 10.0), button);
        w.run(vec![egui::Event::Key { key: egui::Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() }]);
        w.run(vec![egui::Event::PointerMoved(away)]);
        w.idle(30);
        assert!(!w.app.dock.docks[PaneId::VECTOR].out, "{button:?}: another caption pressed, it slid back");
    }
}

/// A strip press gives the pane window the focus, the one focus there
/// is (after it → leaves В1 where it was, Copy holds a metafile and
/// no document; after a press in the view → moves В1): the view's keys
/// stop, Copy gives the pane's diagram; the pane opens on the press.
#[test]
fn a_pane_focus_takes_the_keys_and_copy_from_the_view() {
    use crate::app::PaneId;
    let mut w = Win::new();
    let view = w.app.geo.view_rects.expect("the view").0;
    let at = view.left_top() + Vec2::new(300.0, 60.0);
    w.press(egui::PointerButton::Primary, at, at);
    let b1 = |w: &Win| w.app.active_doc().unwrap().main_cursor;
    let before = b1(&w);
    w.key(egui::Key::ArrowRight);
    assert_ne!(b1(&w), before, "the view has the keys");
    w.app.dock.docks[PaneId::VECTOR].pin();
    w.idle(2);
    let on = w.app.geo.strip_hits[PaneId::VECTOR].buttons[0].center();
    let ev = |pressed| egui::Event::PointerButton { pos: on, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
    w.run(vec![egui::Event::PointerMoved(on), ev(true)]);
    w.idle(1);
    assert!(w.app.dock.docks[PaneId::VECTOR].out, "out on the press");
    w.run(vec![ev(false)]);
    w.idle(14);
    assert_eq!(w.app.chrome.copy_focus, app::CopyFocus::Pane(PaneId::VECTOR));
    let before = b1(&w);
    w.key(egui::Key::ArrowRight);
    assert_eq!(b1(&w), before, "the pane has the keys");
    w.app.dispatch(app::Command::Copy);
    let canvas = w.app.geo.pane_canvas.iter().rev().find(|(p, _)| *p == app::PaneId::VECTOR).map(|(_, r)| *r).expect("the vector diagram");
    assert_eq!(w.app.clip.picture(), Some((canvas.width().round() as usize, canvas.height().round() as usize)), "the pane's diagram");
    assert_eq!(w.app.clip.get(), None, "no document");
}

/// The focus stays with a pane that is still shown when its group
/// changes — the frequency diagram focused, then tabbed into the vector group.
#[test]
fn the_focus_follows_a_pane_into_another_group() {
    use docking::Spot;
    let mut w = Win::new();
    let freq = w.app.geo.pane_canvas.iter().find(|(p, _)| *p == app::PaneId::FREQUENCY).map(|(_, r)| *r).expect("the frequency diagram");
    w.press(egui::PointerButton::Primary, freq.center(), freq.center());
    assert_eq!(w.app.chrome.copy_focus, app::CopyFocus::Diagram(app::PaneId::FREQUENCY));
    w.app.dock.docks[PaneId::FREQUENCY].spot = Spot::Tab(PaneId::VECTOR);
    w.idle(3);
    assert_eq!(w.app.dock.docks.host(PaneId::FREQUENCY), PaneId::VECTOR);
    assert_eq!(w.app.chrome.copy_focus, app::CopyFocus::Diagram(app::PaneId::FREQUENCY), "still shown: the focus stays");
}

/// The focus leaves a standalone pane that closes (#77; the frequency diagram's
/// «×» with its diagram focused, the frame's view holds the focus): a
/// focused diagram's, and a focused property grid's (the start-up
/// layout's differential diagram), so the view's arrow keys work again at
/// once.
#[test]
fn closing_the_pane_that_holds_the_focus_returns_it_to_the_view() {
    use app::{Command, CopyFocus, Pane};
    // A focused diagram.
    let mut w = Win::new();
    let canvas = w.app.geo.pane_canvas.iter().find(|(p, _)| *p == PaneId::FREQUENCY).expect("the frequency diagram").1;
    w.press(egui::PointerButton::Primary, canvas.center(), canvas.center());
    assert_eq!(w.app.chrome.copy_focus, CopyFocus::Diagram(PaneId::FREQUENCY));
    w.app.dispatch(Command::TogglePane(Pane::Frequency));
    w.idle(3);
    assert_eq!(w.app.chrome.copy_focus, CopyFocus::View, "the diagram's pane closed");
    // A focused property grid, in a pane of its own.
    let mut w = Win::new();
    w.app.dock.docks = docking::Docks::default();
    w.idle(3);
    let grid = w.app.geo.pane_grid.first().map(|g| g.1).expect("the differential pane's grid");
    w.press(egui::PointerButton::Primary, grid.center(), grid.center());
    assert_eq!(w.app.chrome.copy_focus, CopyFocus::Grid(PaneId::DIFFERENTIAL));
    w.app.dispatch(Command::TogglePane(Pane::Differential));
    w.idle(3);
    assert_eq!(w.app.chrome.copy_focus, CopyFocus::View, "the grid's pane closed");
    // The view's keys work again without a press in it.
    let before = w.view_state();
    w.key(egui::Key::ArrowRight);
    assert_ne!(w.view_state(), before, "the arrow key reaches the view");
}

/// A pane of a tabbed group that closes keeps the focus it held (the
/// start-up layout: the vector diagram focused, its «×» pressed and
/// the ribbon's toggle, the circle tab still there or not: the hidden
/// pane's window is still the focus window — copy took its diagram's
/// picture at its last size, and no document): only a pane of its
/// own, whose control bar hides, hands the focus to the view (#112).
#[test]
fn a_tabbed_pane_that_closes_keeps_the_focus() {
    use app::{Command, CopyFocus, Pane};
    use egui::PointerButton::Primary;
    // The focused diagram of the front tab.
    let mut w = Win::new();
    w.app.active_doc_mut().unwrap().selection.insert(app::ChanKey::Analog(0));
    let canvas = w.app.geo.pane_canvas.iter().find(|(p, _)| *p == PaneId::VECTOR).expect("the vector diagram").1;
    w.press(Primary, canvas.center(), canvas.center());
    w.app.dispatch(Command::TogglePane(Pane::Vector));
    w.idle(3);
    assert_eq!(w.app.panes.front(w.app.dock.docks.members(PaneId::VECTOR)), Some(PaneId::CIRCLE), "the next tab came to the front");
    assert_eq!(w.app.chrome.copy_focus, CopyFocus::Diagram(PaneId::VECTOR), "the hidden pane keeps the focus");
    let before = w.view_state();
    w.key(egui::Key::ArrowRight);
    assert_eq!(w.view_state(), before, "the view's keys stay dead");
    w.app.dispatch(Command::Copy);
    assert_eq!(w.app.clip.picture(), Some((canvas.width().round() as usize, canvas.height().round() as usize)), "the hidden diagram's picture at its last size");
    assert_eq!(w.app.clip.get(), None, "a diagram copy leaves no document");
    // Pressing the pane's caption gave its group the focus: closing the
    // front pane leaves it on that pane.
    let mut w = Win::new();
    let at = Pos2::new(canvas.left() + 60.0, canvas.top() - 10.0);
    w.press(Primary, at, at);
    assert_eq!(w.app.chrome.copy_focus, CopyFocus::Pane(PaneId::VECTOR));
    w.app.dispatch(Command::TogglePane(Pane::Vector));
    w.idle(3);
    assert_eq!(w.app.chrome.copy_focus, CopyFocus::Diagram(PaneId::VECTOR), "the caption's window, hidden, keeps the focus");
    // A property grid, the whole group hidden: the grid's window keeps it and copy takes the document alone.
    let mut w = Win::new();
    w.app.active_doc_mut().unwrap().selection.insert(app::ChanKey::Analog(0));
    w.app.dispatch(Command::ActivatePane(PaneId::CIRCLE));
    w.idle(3);
    let grid = w.app.geo.pane_grid.first().map(|g| g.1).expect("the circle pane's grid");
    w.press(Primary, grid.center(), grid.center());
    assert_eq!(w.app.chrome.copy_focus, CopyFocus::Grid(PaneId::CIRCLE));
    for p in [Pane::Circle, Pane::Vector, Pane::Differential] {
        w.app.dispatch(Command::TogglePane(p));
    }
    w.idle(3);
    assert_eq!(w.app.chrome.copy_focus, CopyFocus::Grid(PaneId::CIRCLE), "the group is gone, the grid's window keeps the focus");
    w.app.dispatch(Command::Copy);
    assert_eq!(w.app.clip.picture(), None);
    assert!(w.app.clip.get().is_some_and(|t| t.contains("<channels")), "the document alone");
    // Shown again, the same window: the focus is still on it.
    w.app.dispatch(Command::TogglePane(Pane::Circle));
    w.idle(3);
    assert_eq!(w.app.chrome.copy_focus, CopyFocus::Grid(PaneId::CIRCLE));
}

/// The same through the pane's caption «×» (#77): the press on the
/// button first gives the pane the focus, and closing takes it back.
#[test]
fn closing_a_pane_with_its_caption_button_returns_the_focus_to_the_view() {
    use app::CopyFocus;
    use crate::app::PaneId;
    // The caption sits right over the pane's window, its «×» 11 px in from the group's right edge.
    let close_button = |w: &Win, unit: PaneId, window_top: f32| {
        let r = w.app.geo.dock_rects.at(unit).expect("the group's rect");
        Pos2::new(r.right() - dpi::s(11.0), window_top - dpi::s(10.0))
    };
    // A focused diagram.
    let mut w = Win::new();
    let canvas = w.app.geo.pane_canvas.iter().find(|(p, _)| *p == PaneId::FREQUENCY).expect("the frequency diagram").1;
    w.press(egui::PointerButton::Primary, canvas.center(), canvas.center());
    assert_eq!(w.app.chrome.copy_focus, CopyFocus::Diagram(PaneId::FREQUENCY));
    let at = close_button(&w, PaneId::FREQUENCY, canvas.top());
    w.press(egui::PointerButton::Primary, at, at);
    assert!(!w.app.panes.visible(PaneId::FREQUENCY), "the caption button closed the pane");
    assert_eq!(w.app.chrome.copy_focus, CopyFocus::View, "the diagram's pane closed");
    let before = w.view_state();
    w.key(egui::Key::ArrowRight);
    assert_ne!(w.view_state(), before, "the arrow key reaches the view");
    // A focused property grid.
    let mut w = Win::new();
    w.app.dock.docks = docking::Docks::default();
    w.idle(3);
    let grid = w.app.geo.pane_grid.first().map(|g| g.1).expect("the differential pane's grid");
    w.press(egui::PointerButton::Primary, grid.center(), grid.center());
    assert_eq!(w.app.chrome.copy_focus, CopyFocus::Grid(PaneId::DIFFERENTIAL));
    let at = close_button(&w, PaneId::DIFFERENTIAL, grid.top());
    w.press(egui::PointerButton::Primary, at, at);
    assert!(!w.app.panes.visible(PaneId::DIFFERENTIAL), "the caption button closed the pane");
    assert_eq!(w.app.chrome.copy_focus, CopyFocus::View, "the grid's pane closed");
    let before = w.view_state();
    w.key(egui::Key::ArrowRight);
    assert_ne!(w.view_state(), before, "the arrow key reaches the view");
}

/// The other ways to close a pane after a caption press gave it the
/// focus (#77): the pane menu's «Сховати» (the right-click that opens the
/// menu gives the focus), and the ribbon's toggle.
#[test]
fn closing_a_pane_by_the_menu_or_the_ribbon_after_a_caption_press_returns_the_focus() {
    use app::{Command, CopyFocus, Pane};
    use egui::PointerButton::{Primary, Secondary};
    let caption = |w: &Win| {
        let canvas = w.app.geo.pane_canvas.iter().find(|(p, _)| *p == PaneId::FREQUENCY).expect("the frequency diagram").1;
        Pos2::new(canvas.left() + 60.0, canvas.top() - 10.0)
    };
    // The pane menu's last entry, «Сховати».
    let mut w = Win::new();
    let at = caption(&w);
    w.press(Secondary, at, at);
    assert!(w.app.dock.pane_menu.is_some(), "the pane menu opens");
    assert_eq!(w.app.chrome.copy_focus, CopyFocus::Pane(PaneId::FREQUENCY), "the right-click gave the pane the focus");
    for _ in 0..5 {
        w.key(egui::Key::ArrowDown);
    }
    w.key(egui::Key::Enter);
    w.idle(3);
    assert!(!w.app.panes.visible(PaneId::FREQUENCY), "the menu hid the pane");
    assert_eq!(w.app.chrome.copy_focus, CopyFocus::View, "the menu's «Сховати»");
    let before = w.view_state();
    w.key(egui::Key::ArrowRight);
    assert_ne!(w.view_state(), before, "the arrow key reaches the view");
    // The ribbon's toggle.
    let mut w = Win::new();
    let at = caption(&w);
    w.press(Primary, at, at);
    assert_eq!(w.app.chrome.copy_focus, CopyFocus::Pane(PaneId::FREQUENCY));
    w.app.dispatch(Command::TogglePane(Pane::Frequency));
    w.idle(3);
    assert_eq!(w.app.chrome.copy_focus, CopyFocus::View, "the ribbon toggle");
    let before = w.view_state();
    w.key(egui::Key::ArrowRight);
    assert_ne!(w.view_state(), before, "the arrow key reaches the view");
}

/// Hiding a background tab of the focused pane's group leaves the focus.
#[test]
fn hiding_a_background_tab_keeps_the_pane_focus() {
    use app::{Command, CopyFocus, Pane};
    let mut w = Win::new();
    let canvas = w.app.geo.pane_canvas.iter().find(|(p, _)| *p == PaneId::VECTOR).expect("the vector diagram").1;
    let at = Pos2::new(canvas.left() + 60.0, canvas.top() - 10.0);
    w.press(egui::PointerButton::Primary, at, at);
    assert_eq!(w.app.chrome.copy_focus, CopyFocus::Pane(PaneId::VECTOR));
    w.app.dispatch(Command::TogglePane(Pane::Circle));
    w.idle(3);
    assert!(!w.app.panes.visible(PaneId::CIRCLE));
    assert_eq!(w.app.chrome.copy_focus, CopyFocus::Pane(PaneId::VECTOR), "the shown pane keeps the focus");
}

/// The focus belongs to the window pressed — the slid-out pane over a
/// docked one takes the press, and a press in a docked pane that the
/// slid-out pane covers later does not hold that one out.
#[test]
fn the_focus_is_the_pressed_windows_group() {
    use crate::app::PaneId;
    let mut w = Win::new();
    w.app.dock.docks[PaneId::VECTOR].pin();
    w.idle(3);
    let on = w.app.geo.strip_hits[PaneId::VECTOR].buttons[0].center();
    let away = w.app.geo.view_rects.expect("the view").0.left_top() + Vec2::new(40.0, 40.0);
    let canvas = |w: &Win, p: app::PaneId| w.app.geo.pane_canvas.iter().rev().find(|(q, _)| *q == p).map(|(_, r)| *r);
    let press = |w: &mut Win, at: Pos2| {
        let ev = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        w.run(vec![egui::Event::PointerMoved(at)]);
        w.run(vec![ev(true)]);
        w.run(vec![ev(false)]);
    };
    // Where the slid-out vector diagram will lie over the docked frequency diagram.
    let freq = canvas(&w, app::PaneId::FREQUENCY).expect("the frequency diagram docked");
    w.run(vec![egui::Event::PointerMoved(on)]);
    w.idle(30);
    let over = canvas(&w, app::PaneId::VECTOR).expect("the slid-out vector diagram").intersect(freq);
    assert!(over.is_positive(), "the slid-out pane covers the frequency diagram: {over:?}");
    let at = over.center();
    // Pressed there while out: the vector diagram's.
    press(&mut w, at);
    assert_eq!((w.app.chrome.copy_focus, w.app.focus_group()), (app::CopyFocus::Diagram(app::PaneId::VECTOR), Some(PaneId::VECTOR)));
    press(&mut w, away);
    w.idle(30);
    assert!(!w.app.dock.docks[PaneId::VECTOR].out, "the focus in the view: back");
    // Pressed there while in: the frequency diagram's; out again, away, it slides back.
    press(&mut w, at);
    assert_eq!((w.app.chrome.copy_focus, w.app.focus_group()), (app::CopyFocus::Diagram(app::PaneId::FREQUENCY), Some(w.app.dock.docks.host(PaneId::FREQUENCY))));
    w.run(vec![egui::Event::PointerMoved(on)]);
    w.idle(30);
    assert!(w.app.dock.docks[PaneId::VECTOR].out && w.app.geo.dock_areas.at(PaneId::VECTOR).is_some_and(|a| a.contains(at)));
    w.run(vec![egui::Event::PointerMoved(away)]);
    w.idle(30);
    assert!(!w.app.dock.docks[PaneId::VECTOR].out, "the frequency diagram's focus does not hold the vector pane");
}

/// #143: closing the last visible tab of a slid-out group hides the group
/// and the view has the focus (the group is gone).
#[test]
fn closing_the_last_tab_of_a_slid_out_group_gives_the_view_the_focus() {
    use app::CopyFocus;
    use docking::{Edge, Spot};
    let mut w = Win::new();
    w.app.dock.docks[PaneId::VECTOR].spot = Spot::Edge { edge: Edge::Bottom, outer: true };
    w.app.dock.docks[PaneId::VECTOR].pin();
    w.idle(3);
    w.run(vec![egui::Event::PointerMoved(w.app.geo.strip_hits[PaneId::VECTOR].buttons[0].center())]);
    w.idle(30);
    for p in [PaneId::CIRCLE, PaneId::DIFFERENTIAL] {
        if w.app.dock.docks.members(PaneId::VECTOR).any(|u| u == p) {
            w.app.dispatch(app::Command::HidePane(p));
        }
    }
    w.app.chrome.copy_focus = CopyFocus::Pane(PaneId::VECTOR);
    w.app.close_pane(PaneId::VECTOR);
    assert_eq!(w.app.chrome.copy_focus, CopyFocus::View);
}

/// A press on a pane's tab — the front one's too, with either button —
/// gives the group's front pane the focus (a grid focused in the
/// circle pane, the vector tab pressed: the vector pane's window holds
/// the focus, not the hidden circle pane's grid; #112, #65).
#[test]
fn a_press_on_a_tab_gives_the_front_pane_the_focus() {
    use app::{Command, CopyFocus};
    use egui::PointerButton::{Primary, Secondary};
    let tab = |w: &Win, p| w.app.geo.pane_tab_rects.iter().find(|(q, _)| *q == p).map(|(_, r)| r.center()).expect("the tab");
    let mut w = Win::new();
    w.app.dispatch(Command::ActivatePane(PaneId::CIRCLE));
    w.idle(3);
    let grid = w.app.geo.pane_grid.first().map(|g| g.1).expect("the circle pane's grid");
    w.press(Primary, grid.center(), grid.center());
    assert_eq!(w.app.chrome.copy_focus, CopyFocus::Grid(PaneId::CIRCLE));
    let at = tab(&w, PaneId::VECTOR);
    w.press(Primary, at, at);
    assert_eq!(w.app.panes.front(w.app.dock.docks.members(PaneId::VECTOR)), Some(PaneId::VECTOR), "the tab came to the front");
    assert_eq!(w.app.chrome.copy_focus, CopyFocus::Pane(PaneId::VECTOR), "the shown pane holds the focus");
    // Copy now takes the shown pane's diagram, not the hidden grid's document.
    w.app.dispatch(Command::Copy);
    assert!(w.app.clip.picture().is_some() && w.app.clip.get().is_none(), "the vector diagram's picture alone");
    // The front tab, pressed while a diagram of the group holds the focus.
    let canvas = w.app.geo.pane_canvas.iter().find(|(p, _)| *p == PaneId::VECTOR).expect("the vector diagram").1;
    w.press(Primary, canvas.center(), canvas.center());
    assert_eq!(w.app.chrome.copy_focus, CopyFocus::Diagram(PaneId::VECTOR));
    let at = tab(&w, PaneId::VECTOR);
    w.press(Primary, at, at);
    assert_eq!(w.app.chrome.copy_focus, CopyFocus::Pane(PaneId::VECTOR), "the front tab too");
    // A right press activates the tab and gives the pane the focus.
    w.app.chrome.copy_focus = CopyFocus::View;
    let at = tab(&w, PaneId::CIRCLE);
    w.press(Secondary, at, at);
    assert_eq!(w.app.panes.front(w.app.dock.docks.members(PaneId::VECTOR)), Some(PaneId::CIRCLE));
    assert_eq!(w.app.chrome.copy_focus, CopyFocus::Pane(PaneId::VECTOR), "the right press");
}

/// Every dialog is modal, and the frame it gives the activation back to
/// hands the focus to its view (a diagram's pane focused, the channel dialog
/// opened and closed: the view holds it): a focus held by a pane or by another window is the view's
/// again once the dialog is gone (#65).
#[test]
fn a_dialog_that_closes_hands_the_focus_to_the_view() {
    use app::CopyFocus;
    for before in [CopyFocus::Diagram(app::PaneId::VECTOR), CopyFocus::Grid(app::PaneId::CIRCLE), CopyFocus::Pane(app::PaneId::VECTOR), CopyFocus::Other] {
        let mut w = Win::new();
        w.app.chrome.copy_focus = before;
        w.app.slots.color_dialog = Some(egui::Color32::RED);
        w.idle(3);
        assert!(w.app.slots.modal_up);
        assert_eq!(w.app.chrome.copy_focus, before, "{before:?}: while the dialog is up it is the dialog's, not changed");
        w.app.slots.color_dialog = None;
        w.idle(3);
        assert!(!w.app.slots.modal_up);
        assert_eq!(w.app.chrome.copy_focus, CopyFocus::View, "{before:?}: the dialog closed");
        let at = w.view_state();
        w.key(egui::Key::ArrowRight);
        assert_ne!(w.view_state(), at, "{before:?}: the view's keys work again");
    }
}

/// The frame's own windows that take the focus (the merge bar's
/// combo box and buttons, the document tabs' ▾ button — each a window
/// without an untitled child, so copy puts the view's picture and the
/// document, while the view's keys go to that window), and the
/// document's tab, which gives it to the view (#65).
#[test]
fn the_frames_own_windows_take_the_copy_focus() {
    use app::{ChanKey, CopyFocus};
    use egui::PointerButton::Primary;
    let mut w = Win::new();
    let canvas = w.app.geo.pane_canvas.iter().find(|(p, _)| *p == PaneId::VECTOR).expect("the vector diagram").1;
    let focus_diagram = |w: &mut Win| {
        w.press(Primary, canvas.center(), canvas.center());
        assert_eq!(w.app.chrome.copy_focus, CopyFocus::Diagram(PaneId::VECTOR));
    };
    // The tab list's button at the strip's right end.
    let strip = w.app.geo.mdi_strips[0];
    let list = Pos2::new(strip.right() - 10.0, strip.center().y);
    focus_diagram(&mut w);
    w.press(Primary, list, list);
    assert_eq!(w.app.chrome.copy_focus, CopyFocus::Other, "the tab list's button");
    // Copy asks that window: no diagram, the view's picture and the document.
    w.app.active_doc_mut().unwrap().selection.insert(ChanKey::Analog(0));
    w.app.dispatch(app::Command::Copy);
    assert!(w.app.clip.picture().is_some() && w.app.clip.get().is_some_and(|t| t.contains("<channels")));
    let before = w.view_state();
    w.key(egui::Key::ArrowRight);
    assert_eq!(w.view_state(), before, "the arrow key goes to that window, not the view");
    // The list's popup is closed again by a press elsewhere; a document's tab gives the view the focus.
    w.key(egui::Key::Escape);
    let tab = w.app.geo.doc_tab_rects[0].center();
    focus_diagram(&mut w);
    w.press(Primary, tab, tab);
    assert_eq!(w.app.chrome.copy_focus, CopyFocus::View, "the document's tab");
    // The merge bar after a paste: the combo box and the two buttons that are enabled.
    let mut w = Win::new();
    w.app.active_doc_mut().unwrap().selection.insert(ChanKey::Analog(0));
    w.app.copy_channels_for_merge();
    w.app.paste_channels_for_merge();
    w.idle(3);
    assert!(w.app.merge.is_some(), "the merge bar is up");
    let controls = w.app.geo.focus_other.clone();
    assert_eq!(controls.len(), 4, "the method combo, «Синхронізація», «Об’єднати», the tab list's button: {controls:?}");
    // (The last one is the tab list's; «Об’єднати» takes the bar away.)
    for r in controls.into_iter().take(3) {
        w.app.chrome.copy_focus = CopyFocus::Diagram(PaneId::VECTOR);
        w.press(Primary, r.center(), r.center());
        assert_eq!(w.app.chrome.copy_focus, CopyFocus::Other, "{r:?}");
    }
}

/// A press on the ribbon or the status bar leaves the
/// keyboard focus where it was (#186: the merge bar's combo box
/// keeps it through presses on a ribbon tab and on ribbon buttons, and ↓
/// then changes the method): egui's focus stays on the bar's control.
#[test]
fn a_press_on_the_ribbon_leaves_the_bars_focus_where_it_was() {
    use app::ChanKey;
    use egui::PointerButton::Primary;
    let mut w = Win::new();
    w.app.active_doc_mut().unwrap().selection.insert(ChanKey::Analog(0));
    w.app.copy_channels_for_merge();
    w.app.paste_channels_for_merge();
    w.idle(3);
    let combo = w.app.geo.focus_other[0];
    let method = |w: &Win| w.app.merge.as_ref().unwrap().method;
    w.press(Primary, combo.center(), combo.center());
    w.key(egui::Key::Escape);
    let ribbon = w.app.geo.keep_focus_rects[0];
    let blank = Pos2::new(ribbon.center().x + 100.0, ribbon.top() + 8.0);
    w.press(Primary, blank, blank);
    w.key(egui::Key::ArrowDown);
    assert_eq!(method(&w), 1, "↓ still reaches the combo box after a press on the ribbon");
    // The status bar, too.
    let status = *w.app.geo.keep_focus_rects.last().unwrap();
    w.press(Primary, status.center(), status.center());
    w.key(egui::Key::ArrowDown);
    assert_eq!(method(&w), 2, "and after a press on the status bar");
    // A press on the bar's own button takes the focus (nothing to keep).
    let sync = w.app.geo.focus_other[1];
    w.press(Primary, sync.center(), sync.center() + Vec2::new(0.0, 200.0));
    w.press(Primary, blank, blank);
    w.key(egui::Key::Space);
    assert!(!w.app.merge.as_ref().unwrap().status.is_empty(), "the button kept the focus through the ribbon press");
}

/// A press on the ▾ of a document group that is not the active one
/// (two groups): the button holds the focus and the active
/// document stays (the title does not change); a pick from its list
/// activates that document, which focuses its view (#148).
#[test]
fn the_list_button_of_another_document_group_keeps_the_focus() {
    use app::CopyFocus;
    use egui::PointerButton::Primary;
    let mut w = Win::new();
    w.app.dispatch(app::Command::Demo);
    w.idle(2);
    w.app.new_group_after(1, 0, true);
    w.idle(3);
    assert_eq!(w.app.group_count(), 2);
    let active = w.app.active;
    let strip = w.app.geo.mdi_strips[0];
    let list = Pos2::new(strip.right() - 10.0, strip.center().y);
    w.press(Primary, list, list);
    w.idle(3);
    assert_eq!(w.app.active, active, "the press activates nothing");
    assert_eq!(w.app.chrome.copy_focus, CopyFocus::Other, "the button holds the focus");
    assert!(w.app.mdi.doc_list_open, "its list is open");
}

/// The lane's rename box and the level editor are windows over the view
/// (children of it): a press in one is a press in the view, which holds
/// the focus then — not in a popup that leaves it where it was (#83).
#[test]
fn a_press_in_an_editor_over_the_view_gives_the_view_the_focus() {
    use app::CopyFocus;
    use egui::PointerButton::Primary;
    let mut w = Win::new();
    let canvas = w.app.geo.pane_canvas.iter().find(|(p, _)| *p == PaneId::VECTOR).expect("the vector diagram").1;
    let mut seen = 0;
    for edit in ["fv_rename", "fv_level_edit"] {
        w.press(Primary, canvas.center(), canvas.center());
        assert_eq!(w.app.chrome.copy_focus, CopyFocus::Diagram(PaneId::VECTOR));
        if edit == "fv_rename" {
            w.app.drags.rename_edit = Some((0, "Ia".into()));
        } else {
            w.app.drags.rename_edit = None;
            w.app.drags.level_edit = Some((0, "1.00".into()));
        }
        w.idle(3);
        let Some(r) = w.ctx.memory(|m| m.area_rect(egui::Id::new(edit).with(0usize))) else { continue };
        seen += 1;
        w.press(Primary, r.center(), r.center());
        assert_eq!(w.app.chrome.copy_focus, CopyFocus::View, "{edit}: the press in the editor");
        w.app.drags.rename_edit = None;
        w.app.drags.level_edit = None;
    }
    assert!(seen > 0, "an editor was up");
    // A menu or a combo box's list over the view takes no focus: the
    // window that holds it keeps it.
    let (full, _) = w.app.geo.view_rects.expect("the view");
    let at = full.min + Vec2::new(180.0, 200.0);
    let cover = Rect::from_center_size(at, Vec2::splat(60.0));
    for before in [CopyFocus::Other, CopyFocus::Diagram(PaneId::VECTOR)] {
        w.app.chrome.copy_focus = before;
        for pressed in [None, Some(true), Some(false), None] {
            let events = match pressed {
                None => vec![egui::Event::PointerMoved(at)],
                Some(pressed) => vec![egui::Event::PointerButton { pos: at, button: Primary, pressed, modifiers: Default::default() }],
            };
            let t = w.ctx.input(|i| i.time) + 0.05;
            let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1320.0, 860.0))), time: Some(t), events, ..Default::default() };
            let app = &mut w.app;
            let _ = w.ctx.run(raw, |ctx| {
                egui::Area::new(egui::Id::new("test_popup")).order(egui::Order::Foreground).fixed_pos(cover.min).show(ctx, |ui| {
                    ui.allocate_exact_size(cover.size(), egui::Sense::click());
                });
                app.frame_ui(ctx);
            });
        }
        assert_eq!(w.app.chrome.copy_focus, before, "a popup over the view took the press");
    }
}

/// Every way the active document changes — the tab list's pick (the ▾
/// button leaves `Other` until then), opening, closing — focuses the
/// activated document's view (MDI activation); a system file dialog
/// closed unanswered does not (#65).
#[test]
fn a_new_active_document_gives_the_view_the_focus() {
    use app::{Command, CopyFocus};
    let mut w = Win::new();
    w.app.dispatch(Command::Demo);
    w.idle(3);
    assert_eq!(w.app.docs.len(), 2);
    for before in [CopyFocus::Other, CopyFocus::Diagram(PaneId::VECTOR), CopyFocus::Pane(PaneId::VECTOR), CopyFocus::Grid(PaneId::CIRCLE)] {
        // The tab list's pick: the other document.
        let other = 1 - w.app.active.unwrap();
        w.app.chrome.copy_focus = before;
        w.app.dispatch(Command::ActivateDoc(other));
        w.idle(2);
        assert_eq!(w.app.chrome.copy_focus, CopyFocus::View, "{before:?}: activated");
        // Closing the active one.
        w.app.chrome.copy_focus = before;
        w.app.dispatch(Command::CloseDoc(w.app.active.unwrap()));
        w.idle(2);
        assert_eq!(w.app.chrome.copy_focus, CopyFocus::View, "{before:?}: closed");
        // Opening one.
        w.app.chrome.copy_focus = before;
        w.app.dispatch(Command::Demo);
        w.idle(2);
        assert_eq!(w.app.chrome.copy_focus, CopyFocus::View, "{before:?}: opened");
        // Nothing else does it. (A system file dialog closed
        // unanswered leaves the focus where it was; it cannot be
        // driven headless, so the rule is not tested here.)
        w.app.chrome.copy_focus = before;
        w.idle(3);
        assert_eq!(w.app.chrome.copy_focus, before, "{before:?}: left alone");
    }
}
