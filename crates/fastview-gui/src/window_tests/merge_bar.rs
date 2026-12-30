//! The merge bar: its place, its keys, and how long it stays.

use super::*;

/// The merge bar's close button (message-bar mode): the bar
/// goes, and with a pasted channel still pending the paste is undone.
#[test]
fn closing_the_merge_bar_undoes_a_pending_paste() {
    use egui::PointerButton::Primary;
    let mut w = Win::new();
    let ai = w.app.active.unwrap();
    w.app.docs[ai].selection = [app::ChanKey::Analog(0)].into_iter().collect();
    w.app.copy_channels_for_merge();
    let n = w.app.docs[ai].computed.len();
    w.app.paste_channels_for_merge();
    w.idle(3);
    assert!(w.app.merge.is_some() && w.app.docs[ai].computed.len() == n + 1);
    let at = w.app.merge.as_ref().and_then(|m| m.close).expect("the close button drawn").center();
    w.press(Primary, at, at);
    w.idle(2);
    assert!(w.app.merge.is_none(), "the bar hidden");
    assert_eq!(w.app.docs[ai].computed.len(), n, "the paste undone");
}

/// #155: the merge bar's stored close rectangle is the one `caption_close` draws, at every display scale — a
/// click at either corner just inside it closes the bar (the stored one was 20 px from the right and 17 square
/// at any scale, so above 100 % its far corner lay outside the drawn button).
#[test]
fn the_merge_bars_close_rect_is_where_it_is_drawn_at_every_scale() {
    use egui::PointerButton::Primary;
    for dpi in [96, 120, 144, 158] {
        for corner in [0, 1] {
            dpi::set(dpi);
            let mut w = Win::new();
            let ai = w.app.active.unwrap();
            w.app.docs[ai].selection = [app::ChanKey::Analog(0)].into_iter().collect();
            w.app.copy_channels_for_merge();
            w.app.paste_channels_for_merge();
            w.idle(3);
            let r = w.app.merge.as_ref().and_then(|m| m.close).expect("the close button drawn");
            assert_eq!(r.size(), Vec2::splat(dpi::s(17.0)), "{dpi}: 17 px square at 100 %");
            let at = if corner == 0 { r.min + Vec2::splat(1.0) } else { r.max - Vec2::splat(1.0) };
            w.press(Primary, at, at);
            assert!(w.app.merge.is_none(), "{dpi}: a click inside the stored rect (corner {corner}) closes the bar");
        }
    }
    dpi::set(96);
}

/// #231: the undo of a lane paste leaves the merge bar up, and so does the redo (the bar stays through both; a
/// close of the bar is what hides it).
#[test]
fn the_merge_bar_stays_through_the_undo_and_redo_of_a_paste() {
    let mut w = Win::new();
    let ai = w.app.active.unwrap();
    w.app.docs[ai].selection = [app::ChanKey::Analog(0)].into_iter().collect();
    w.app.copy_channels_for_merge();
    w.app.paste_channels_for_merge();
    w.idle(3);
    assert!(w.app.merge.is_some() && !w.app.docs[ai].pending.is_empty());
    let pasted = w.app.docs[ai].pending[0].name().to_string();
    w.app.dispatch(app::Command::Undo);
    w.idle(3);
    assert!(w.app.docs[ai].pending.is_empty(), "the paste is undone");
    assert!(w.app.merge.is_some(), "the merge bar stays through the undo");
    // «Канал 2» keeps the text of the lane it showed.
    assert_eq!(w.app.merge.as_ref().unwrap().last2.as_deref(), Some(pasted.as_str()), "«Канал 2» keeps its lane's name");
    w.app.dispatch(app::Command::Redo);
    w.idle(3);
    assert!(!w.app.docs[ai].pending.is_empty(), "the paste is back");
    assert!(w.app.merge.is_some(), "the merge bar stays through the redo");
    w.app.dispatch(app::Command::Undo);
    w.idle(3);
    assert!(w.app.merge.is_some(), "and through a second undo");
    // A merge still hides it.
    w.app.dispatch(app::Command::Redo);
    w.idle(3);
    w.app.merge_records();
    w.idle(2);
    assert!(w.app.merge.is_none(), "«Об’єднати» hides the bar");
}

/// #231: the kept merge bar stays over another document and after the last one is closed, its combos as
/// they were drawn (they are not refilled).
#[test]
fn the_kept_merge_bar_outlives_the_document_switch_and_close() {
    let mut w = Win::new();
    let ai = w.app.active.unwrap();
    w.app.docs[ai].selection = [app::ChanKey::Analog(0)].into_iter().collect();
    w.app.copy_channels_for_merge();
    w.app.paste_channels_for_merge();
    w.idle(3);
    w.app.dispatch(app::Command::Undo);
    w.idle(3);
    let (l1, l2) = {
        let m = w.app.merge.as_ref().expect("kept");
        (m.last1.clone(), m.last2.clone())
    };
    assert!(l1.is_some() && l2.is_some());
    w.app.dispatch(app::Command::Demo);
    w.idle(3);
    assert!(w.app.docs.len() == 2 && w.app.merge.is_some(), "another document in front: the bar stays");
    assert_eq!(w.app.merge.as_ref().unwrap().last1, l1, "«Канал 1» is not refilled from the other document");
    w.app.dispatch(app::Command::CloseDoc(1));
    w.app.dispatch(app::Command::CloseDoc(0));
    w.idle(3);
    assert!(w.app.docs.is_empty() && w.app.merge.is_some(), "no document open: the bar stays");
    assert_eq!((w.app.merge.as_ref().unwrap().last1.clone(), w.app.merge.as_ref().unwrap().last2.clone()), (l1, l2));
}

/// #261 follow-up (two runs, each record shortened by 4 ms = its trigger offset, as after any merge):
/// «Об’єднати» pressed over a record with nothing pending runs the whole routine and hides the bar.
#[test]
fn the_merge_button_with_nothing_pending_merges_all_the_same() {
    let mut w = Win::new();
    let ai = w.app.active.unwrap();
    w.app.docs[ai].selection = [app::ChanKey::Analog(0)].into_iter().collect();
    w.app.copy_channels_for_merge();
    w.app.paste_channels_for_merge();
    w.idle(3);
    // The reference: the ordinary merge of the pending lane.
    let mut r = Win::new();
    let ri = r.app.active.unwrap();
    r.app.docs[ri].selection = [app::ChanKey::Analog(0)].into_iter().collect();
    r.app.copy_channels_for_merge();
    r.app.paste_channels_for_merge();
    r.app.merge_records();
    let shortened = r.app.docs[ri].osc.time.len();
    // Another record in front, nothing pending in it.
    w.app.dispatch(app::Command::Demo);
    w.idle(3);
    let front = w.app.active.unwrap();
    assert!(w.app.docs[front].pending.is_empty() && w.app.merge.is_some());
    let before = w.app.docs[front].osc.time.len();
    w.app.merge_records();
    assert!(shortened < before, "a merge shortens the record");
    assert_eq!(w.app.docs[front].osc.time.len(), shortened, "the same shortening with nothing pending");
    assert!(w.app.merge.is_none(), "the bar is hidden");
    assert!(w.app.docs[front].set.modified, "the record is marked");
}

/// #261 (a pasted lane pending in one record, a second record opened, the first closed): the merge bar stays
/// over another document, back on the pasted one it shows its lanes again, and it stays after the pasted-into
/// document is closed with its paste still pending — its combos as last drawn, never refilled from the other
/// record. The bar's own close button hides it; with nothing pending in the front document it undoes nothing.
#[test]
fn the_merge_bar_with_a_pending_paste_outlives_the_document_switch_and_close() {
    let mut w = Win::new();
    let ai = w.app.active.unwrap();
    w.app.docs[ai].selection = [app::ChanKey::Analog(0)].into_iter().collect();
    w.app.copy_channels_for_merge();
    w.app.paste_channels_for_merge();
    w.idle(3);
    assert!(w.app.merge.is_some() && !w.app.docs[ai].pending.is_empty(), "a paste is pending");
    let (l1, l2) = {
        let m = w.app.merge.as_ref().unwrap();
        (m.last1.clone(), m.last2.clone())
    };
    assert!(l1.is_some() && l2.is_some(), "the combos were filled from the pasted document");
    // Another document comes to the front.
    w.app.dispatch(app::Command::Demo);
    w.idle(3);
    assert!(w.app.docs.len() == 2 && w.app.active == Some(1), "the second record is in front");
    assert!(w.app.merge.is_some(), "the bar stays over the other document");
    assert_eq!(w.app.merge.as_ref().unwrap().last1, l1, "«Канал 1» is not refilled from it");
    assert_eq!(w.app.merge.as_ref().unwrap().last2, l2, "«Канал 2» is not refilled from it");
    assert!(!w.app.docs[ai].pending.is_empty(), "the paste is still pending in the first record");
    // Back on the pasted record the bar shows its lanes.
    w.app.dispatch(app::Command::ActivateDoc(0));
    w.idle(3);
    assert!(w.app.merge.is_some() && !w.app.docs[0].pending.is_empty());
    // The pasted-into record closes with its paste pending: the bar stays.
    // «Ні» to the save question the paste brings (#574).
    w.app.docs[0].set.modified = false;
    w.app.dispatch(app::Command::CloseDoc(0));
    w.idle(3);
    assert_eq!(w.app.docs.len(), 1, "the pasted record is closed");
    assert!(w.app.merge.is_some(), "the bar stays after the pasted-into record closed");
    assert_eq!((w.app.merge.as_ref().unwrap().last1.clone(), w.app.merge.as_ref().unwrap().last2.clone()), (l1, l2));
    // Its close button hides it; the front record had nothing pending, so nothing is undone.
    let undo_before = w.app.docs[0].undo.len();
    let at = w.app.merge.as_ref().and_then(|m| m.close).expect("the close button drawn").center();
    w.press(egui::PointerButton::Primary, at, at);
    w.idle(2);
    assert!(w.app.merge.is_none(), "the bar hidden");
    assert_eq!(w.app.docs[0].undo.len(), undo_before, "no undo ran");
}

/// The merge bar with no document open (#305; after the pasted-into record closed,
/// «Синхронізація» and «Об’єднати» stay enabled, as the method combo does, and a click on either does nothing:
/// the bar stays and nothing is merged).
#[test]
fn the_merge_bar_with_no_document_keeps_its_buttons_enabled_and_inert() {
    use egui::PointerButton::Primary;
    let mut w = Win::new();
    let ai = w.app.active.unwrap();
    w.app.docs[ai].selection = [app::ChanKey::Analog(0)].into_iter().collect();
    w.app.copy_channels_for_merge();
    w.app.paste_channels_for_merge();
    w.idle(3);
    // «Ні» to the save question the paste brings (#574).
    w.app.docs[0].set.modified = false;
    w.app.dispatch(app::Command::CloseDoc(0));
    w.idle(3);
    assert!(w.app.docs.is_empty() && w.app.merge.is_some(), "no document, the bar stays");
    // The method combo and the two buttons come first among the bar's controls.
    let controls = w.app.geo.focus_other.clone();
    assert!(controls.len() >= 3, "the bar's controls are drawn: {controls:?}");
    for r in controls.into_iter().take(3).skip(1) {
        // The press reaches an enabled button: it takes the keyboard focus (a greyed one would not).
        w.ctx.memory_mut(|m| m.surrender_focus(m.focused().unwrap_or(egui::Id::NULL)));
        w.idle(2);
        assert!(w.ctx.memory(|m| m.focused()).is_none(), "nothing holds the focus before the press");
        w.press(Primary, r.center(), r.center());
        w.idle(2);
        assert!(w.ctx.memory(|m| m.focused()).is_some(), "the press on {r:?} reached an enabled button");
        assert!(w.app.merge.is_some(), "a click on {r:?} hides nothing");
        assert!(w.app.merge.as_ref().unwrap().status.is_empty(), "and merges nothing");
    }
}

/// The merge bar's method combo box holding the focus takes ↑ / ↓ as a
/// combo box does, one choice each (a press on it, then ↓ / ↑
/// change the method; Tab goes nowhere, a bar is no dialog), and the
/// view's arrow keys stay off (#145).
#[test]
fn the_merge_bars_combo_takes_the_arrow_keys() {
    use app::ChanKey;
    use egui::PointerButton::Primary;
    let mut w = Win::new();
    w.app.active_doc_mut().unwrap().selection.insert(ChanKey::Analog(0));
    w.app.copy_channels_for_merge();
    w.app.paste_channels_for_merge();
    w.idle(3);
    let combo = w.app.geo.focus_other[0];
    let method = |w: &Win| w.app.merge.as_ref().unwrap().method;
    assert_eq!(method(&w), 0);
    // The press opens the list; the click at the focus window closes it.
    w.press(Primary, combo.center(), combo.center());
    w.key(egui::Key::Escape);
    let before = w.view_state();
    w.key(egui::Key::ArrowDown);
    assert_eq!(method(&w), 1, "↓ picks the next method");
    w.key(egui::Key::ArrowDown);
    assert_eq!(method(&w), 2);
    w.key(egui::Key::ArrowDown);
    assert_eq!(method(&w), 2, "the last one stays");
    w.key(egui::Key::ArrowUp);
    assert_eq!(method(&w), 1, "↑ the previous");
    assert_eq!(w.view_state(), before, "the view's keys are off");
    // F4 drops the list (Space does nothing); Esc closes it, the focus stays.
    let open = |w: &Win| w.ctx.data(|d| d.get_temp::<bool>(egui::Id::new("merge_method").with("open"))).unwrap_or(false);
    w.key(egui::Key::Space);
    assert!(!open(&w), "Space does nothing");
    w.key(egui::Key::F4);
    assert!(open(&w), "F4 drops the list");
    w.key(egui::Key::Escape);
    assert!(!open(&w));
    w.key(egui::Key::ArrowUp);
    assert_eq!(method(&w), 0, "the focus stayed");
}

/// A pane that slides out on hover (a foreground layer, no press) does not take the merge bar's
/// keyboard focus (re-review of #186).
#[test]
fn a_pane_sliding_out_on_hover_leaves_the_merge_bars_focus() {
    use app::ChanKey;
    use crate::app::PaneId;
    use egui::PointerButton::Primary;
    let mut w = Win::new();
    w.app.active_doc_mut().unwrap().selection.insert(ChanKey::Analog(0));
    w.app.copy_channels_for_merge();
    w.app.paste_channels_for_merge();
    w.app.dock.docks[PaneId::VECTOR].pin();
    w.idle(3);
    let combo = w.app.geo.focus_other[0];
    w.press(Primary, combo.center(), combo.center());
    w.key(egui::Key::Escape);
    w.run(vec![egui::Event::PointerMoved(w.app.geo.strip_hits[PaneId::VECTOR].buttons[0].center())]);
    w.idle(30);
    assert!(w.app.dock.docks[PaneId::VECTOR].out, "the hover slid it out");
    w.key(egui::Key::ArrowDown);
    assert_eq!(w.app.merge.as_ref().unwrap().method, 1, "↓ still reaches the combo box");
}

/// A dialog or a menu opened by the press that would keep the bar's focus has the keys, not the
/// merge bar behind it (review: Ctrl+P / the QAT print button, then ↓ changed the method).
#[test]
fn a_dialog_or_menu_takes_the_keys_from_the_merge_bar() {
    use app::ChanKey;
    use egui::PointerButton::Primary;
    let setup = || {
        let mut w = Win::new();
        w.app.active_doc_mut().unwrap().selection.insert(ChanKey::Analog(0));
        w.app.copy_channels_for_merge();
        w.app.paste_channels_for_merge();
        w.idle(3);
        let combo = w.app.geo.focus_other[0];
        w.press(Primary, combo.center(), combo.center());
        w.key(egui::Key::Escape);
        w
    };
    let method = |w: &Win| w.app.merge.as_ref().unwrap().method;
    let mut w = setup();
    w.app.dispatch(app::Command::Settings);
    w.idle(3);
    w.key(egui::Key::ArrowDown);
    assert_eq!(method(&w), 0, "a dialog is up: ↓ does not reach the merge bar");
    // The application menu opened by a press on the ribbon's button.
    let mut w = setup();
    let button = Pos2::new(62.0, 116.0);
    w.press(Primary, button, button);
    w.key(egui::Key::ArrowDown);
    assert_eq!(method(&w), 0, "a menu is up: ↓ does not reach the merge bar");
}

/// «Синхронізація» holding the focus (a press let go outside it) is
/// pressed by Space and by Enter (the status line fills with
/// neither a click), as the tab list's ▾ button opens its list by both
/// and takes no arrow (#145).
#[test]
fn the_merge_bars_buttons_and_the_tab_lists_button_take_space_and_enter() {
    use app::ChanKey;
    use egui::PointerButton::Primary;
    for key in [egui::Key::Space, egui::Key::Enter] {
        let mut w = Win::new();
        w.app.active_doc_mut().unwrap().selection.insert(ChanKey::Analog(0));
        w.app.copy_channels_for_merge();
        w.app.paste_channels_for_merge();
        w.idle(3);
        let sync = w.app.geo.focus_other[1];
        w.press(Primary, sync.center(), sync.center() + Vec2::new(0.0, 200.0));
        assert!(w.app.merge.as_ref().unwrap().status.is_empty(), "no click: nothing synchronised");
        w.key(key);
        assert!(!w.app.merge.as_ref().unwrap().status.is_empty(), "{key:?} presses the focused button");
    }
    // The ▾ at the document strip's end.
    for (key, opens) in [(egui::Key::Space, true), (egui::Key::Enter, true), (egui::Key::ArrowDown, false), (egui::Key::ArrowUp, false)] {
        let mut w = Win::new();
        let strip = w.app.geo.mdi_strips[0];
        let list = Pos2::new(strip.right() - 10.0, strip.center().y);
        // The press opens the list; Esc closes it, the button keeps the focus.
        w.press(Primary, list, list);
        w.key(egui::Key::Escape);
        w.idle(2);
        let open = |w: &Win| w.app.mdi.doc_list_open;
        assert!(!open(&w), "closed");
        w.key(key);
        w.idle(2);
        assert_eq!(open(&w), opens, "{key:?}");
    }
}

/// «Об’єднати» holding the focus (a press let go outside it) is not
/// pressed by Space nor by Enter, while a click merges (#182: the
/// handler and the button's style are the same as «Синхронізація»'s, which
/// both keys press; the key does nothing on «Об’єднати»).
#[test]
fn the_merge_button_ignores_space_and_enter() {
    use app::ChanKey;
    use egui::PointerButton::Primary;
    for key in [egui::Key::Space, egui::Key::Enter] {
        let mut w = Win::new();
        w.app.active_doc_mut().unwrap().selection.insert(ChanKey::Analog(0));
        w.app.copy_channels_for_merge();
        w.app.paste_channels_for_merge();
        w.idle(3);
        let join = w.app.geo.focus_other[2];
        w.press(Primary, join.center(), join.center() + Vec2::new(0.0, 200.0));
        assert!(w.app.merge.is_some(), "no click: the bar stays");
        w.key(key);
        w.idle(2);
        assert!(w.app.merge.is_some(), "{key:?} does not press «Об’єднати»");
        assert!(!w.app.active_doc().unwrap().pending.is_empty(), "{key:?}: the pasted lane is still pending");
    }
    let mut w = Win::new();
    w.app.active_doc_mut().unwrap().selection.insert(ChanKey::Analog(0));
    w.app.copy_channels_for_merge();
    w.app.paste_channels_for_merge();
    w.idle(3);
    let join = w.app.geo.focus_other[2];
    w.press(Primary, join.center(), join.center());
    w.idle(2);
    assert!(w.app.merge.is_none(), "a click merges and the bar hides");
}

/// The merge bar's button keeps the focus when the merge hides the bar
/// («Об’єднати» pressed, the bar gone: the focus still names the
/// hidden button): the view's keys stay dead and copy takes the view's
/// picture and the document (#65).
#[test]
fn the_focus_stays_on_the_merge_button_when_the_bar_hides() {
    use app::{ChanKey, CopyFocus};
    use egui::PointerButton::Primary;
    let mut w = Win::new();
    w.app.active_doc_mut().unwrap().selection.insert(ChanKey::Analog(0));
    w.app.copy_channels_for_merge();
    w.app.paste_channels_for_merge();
    w.idle(3);
    let join = w.app.geo.focus_other[2];
    w.press(Primary, join.center(), join.center());
    w.idle(3);
    assert!(w.app.merge.is_none(), "the bar is gone");
    assert_eq!(w.app.chrome.copy_focus, CopyFocus::Other, "the hidden button holds the focus");
    let before = w.view_state();
    w.key(egui::Key::ArrowRight);
    assert_eq!(w.view_state(), before, "the view's keys are dead");
    w.app.active_doc_mut().unwrap().selection.insert(ChanKey::Analog(0));
    w.app.dispatch(app::Command::Copy);
    assert!(w.app.clip.picture().is_some() && w.app.clip.get().is_some());
}
