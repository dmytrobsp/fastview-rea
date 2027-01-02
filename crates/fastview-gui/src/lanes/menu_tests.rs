//! Tests of the lanes' context menus.

use super::*;
use super::harness::*;
use crate::app::Command;
use crate::testkit::{demo_app, event};

/// The menu rows: a checked item's `checked` box in the column (its
/// image in it, or a tick / bullet without one), none for an unchecked
/// one.
#[test]
fn menu_rows_tick_only_checked_items() {
    let mut h = Harness::new();
    h.app.active_doc_mut().unwrap().chans[0].invert = true;
    h.app.active_doc_mut().unwrap().chans[0].on_vector = true;
    let top = h.row(0);
    h.button(top, egui::PointerButton::Secondary);
    assert!(h.app.lane_menu.is_some());
    let texts: Vec<String> = h.shapes.iter().filter_map(|c| if let Shape::Text(t) = &c.shape { Some(t.galley.text().to_string()) } else { None }).collect();
    assert!(texts.iter().any(|t| *t == tr("cmenu-invert")));
    let before = |mark: &str, label: &str| texts.windows(2).any(|w| w[0] == mark && w[1] == label);
    assert!(before("•", &tr("cmenu-on-vector")), "SetRadio: a bullet");
    assert_eq!(texts.iter().filter(|t| *t == "✓").count(), 0, "items with an image show it, not a tick");
    // The menu's own boxes (the header's selected fill and checked toggle face lie inside the lane panel's clip).
    let boxes = h.shapes.iter().filter(|c| c.clip_rect.min == Pos2::ZERO && crate::outline::read(&c.shape).is_some_and(|b| b.1 == crate::theme::CHECKED)).count();
    assert_eq!(boxes, 3, "Invert, Instantaneous values and the vector flag");
}

/// The view's menus follow the keyboard as a Win32 popup: ↓ lands on
/// the first enabled row, Enter picks it; the arrows do not move a
/// visor meanwhile.
#[test]
fn view_menus_follow_the_keyboard() {
    let mut h = Harness::new();
    let top = h.row(0);
    h.button(top, egui::PointerButton::Secondary);
    assert!(h.app.lane_menu.is_some());
    let (before, v1) = (h.doc().chans[0].on_freq, h.doc().main_cursor);
    let key = |k| event::key(k);
    h.frame(vec![key(egui::Key::ArrowDown)]);
    h.frame(vec![key(egui::Key::Enter)]);
    h.frame(vec![]);
    assert!(h.app.lane_menu.is_none(), "picked and closed");
    assert_ne!(h.doc().chans[0].on_freq, before, "the first row: «Відображати на частотній діаграмі»");
    assert_eq!(h.doc().main_cursor, v1);
}

/// #533: the channel menu's two items of the display limits, after «Прямокутне збільшення»: «Змінити…» opens the window
/// and is grey without an analog channel selected; «Скинути…» is there only while a selected channel has limits, and
/// drops them (the lane's height stays) as one undo step.
#[test]
fn the_channel_menu_changes_and_resets_the_display_limits() {
    let mut h = Harness::new();
    let rows_of = |h: &Harness| -> Vec<(String, Pos2, Color32)> {
        h.shapes.iter().filter_map(|c| if let Shape::Text(t) = &c.shape { Some((t.galley.text().to_string(), t.pos + t.galley.rect.center().to_vec2(), t.fallback_color)) } else { None }).collect()
    };
    let open = |h: &mut Harness| {
        let top = h.row(0);
        h.button(top, egui::PointerButton::Secondary);
        assert!(h.app.lane_menu.is_some());
        rows_of(h)
    };
    let (zoom, change, reset) = (tr("cmenu-rect-zoom"), tr("cmenu-limits"), tr("cmenu-limits-reset"));
    let texts = open(&mut h);
    let at = texts.iter().position(|t| t.0 == zoom).expect("the rectangle zoom's row");
    assert_eq!(texts[at + 1].0, change, "right after it");
    assert!(!texts.iter().any(|t| t.0 == reset), "no limits to reset");
    h.button(texts[at + 1].1, egui::PointerButton::Primary);
    assert!(h.app.lane_menu.is_none() && h.app.dlg.limits.take().is_some(), "the window opens");
    let d = h.app.active_doc_mut().unwrap();
    d.set_shown_window(ChanKey::Analog(0), 1.0, 2.0);
    d.chans[0].height = Some(1.2);
    h.frame(vec![]);
    let texts = open(&mut h);
    let at = texts.iter().position(|t| t.0 == change).unwrap();
    assert_eq!(texts[at + 1].0, reset);
    h.button(texts[at + 1].1, egui::PointerButton::Primary);
    assert_eq!((h.doc().shown_window(ChanKey::Analog(0)), h.doc().chans[0].height), (None, Some(1.2)));
    h.app.dispatch(Command::Undo);
    assert_eq!((h.doc().shown_window(ChanKey::Analog(0)), h.doc().undo.len()), (Some((1.0, 2.0)), 0), "one step");
    // Limits on a channel that is not selected offer nothing.
    h.app.active_doc_mut().unwrap().set_window_of(ChanKey::Analog(0), None);
    h.app.active_doc_mut().unwrap().set_shown_window(ChanKey::Analog(1), 1.0, 2.0);
    h.frame(vec![]);
    assert!(!open(&mut h).iter().any(|t| t.0 == reset));
    h.frame(vec![event::key(egui::Key::Escape)]);
    h.frame(vec![]);
    // Only a discrete channel selected: grey, and a click does nothing.
    let ink = |texts: &[(String, Pos2, Color32)]| texts.iter().find(|t| t.0 == change).map(|t| (t.1, t.2)).unwrap();
    let enabled = ink(&open(&mut h)).1;
    h.app.active_doc_mut().unwrap().selection = [ChanKey::Digital(0)].into();
    h.frame(vec![]);
    let (pos, off) = ink(&rows_of(&h));
    assert_ne!(off, enabled, "grey");
    h.button(pos, egui::PointerButton::Primary);
    assert!(h.app.dlg.limits.is_none());
}

/// The label of each new channel-menu entry runs its own command (through the real menu: a right click, a click on
/// the row).
#[test]
fn the_new_channel_menu_rows_run_their_commands() {
    let mut h = Harness::new();
    let item = |h: &Harness, label: &str| {
        h.shapes.iter().find_map(|c| if let Shape::Text(t) = &c.shape { (t.galley.text() == label).then(|| t.pos + t.galley.rect.center().to_vec2()) } else { None })
    };
    let pick = |h: &mut Harness, label: &str| {
        let top = h.row(0);
        h.button(top, egui::PointerButton::Secondary);
        let at = item(h, label).unwrap_or_else(|| panic!("{label} is in the menu"));
        h.button(at, egui::PointerButton::Primary);
        assert!(h.app.lane_menu.is_none(), "{label}: picked and closed");
    };
    pick(&mut h, "Колір назви…");
    assert_eq!(h.app.slots.color_target, crate::app::ColorTarget::Name);
    assert!(h.app.slots.color_dialog.is_some());
    h.app.slots.color_dialog = None;
    pick(&mut h, "Колір графіка…");
    assert_eq!(h.app.slots.color_target, crate::app::ColorTarget::Curve);
    assert!(h.app.slots.color_dialog.is_some());
    h.app.slots.color_dialog = None;
    assert_eq!(h.app.drags.rect_zoom, crate::app::RectZoom::Off);
    pick(&mut h, "Прямокутне збільшення");
    assert_eq!(h.app.drags.rect_zoom, crate::app::RectZoom::Armed);
    assert_eq!(h.doc().comment_mode, 0);
    pick(&mut h, "Лінія рівня");
    assert_eq!(h.doc().comment_mode, 2);
    let (n, first) = (h.doc().osc.analog.len(), h.doc().osc.analog[0].id.clone());
    pick(&mut h, "Дублювати канал");
    assert!(h.doc().osc.analog.len() == n + 1 && h.doc().osc.analog[1].id == format!("{first} (2)"));
    h.app.undo();
    pick(&mut h, "Видалити канал");
    assert!(h.doc().osc.analog.len() == n - 1 && h.doc().osc.analog[0].id != first);
    // The last row, for every selected channel; off when nothing would be left.
    let d = h.app.active_doc_mut().unwrap();
    d.selection = (0..n - 1).map(ChanKey::Analog).collect();
    let label = |d: &crate::app::Doc| count_label("cmenu-delete", d.selection.len());
    assert_eq!(label(d), format!("Видалити канали ({})", n - 1));
    d.selection.extend((0..d.osc.digital.len()).map(ChanKey::Digital));
    let label = label(d);
    let top = h.row(0);
    h.button(top, egui::PointerButton::Secondary);
    let at = item(&h, &label).unwrap_or_else(|| panic!("{label} is in the menu"));
    h.button(at, egui::PointerButton::Primary);
    assert_eq!(h.doc().osc.analog.len(), n - 1);
}

/// «Дублювати канал» is greyed out when the record can have no more copies; a click on it picks nothing.
#[test]
fn the_duplicate_row_is_off_without_room_for_a_copy() {
    let mut h = Harness::new();
    let click = |h: &mut Harness| {
        h.app.active_doc_mut().unwrap().selection.clear();
        let top = h.row(0);
        h.button(top, egui::PointerButton::Secondary);
        let row = h.shapes.iter().find_map(|c| if let Shape::Text(t) = &c.shape { (t.galley.text() == "Дублювати канал").then(|| (t.pos + t.galley.rect.center().to_vec2(), t.fallback_color)) } else { None });
        let (at, ink) = row.expect("the row is in the menu");
        h.button(at, egui::PointerButton::Primary);
        (ink == crate::theme::palette().disabled(), h.app.lane_menu.is_some())
    };
    // As many copies as channels, for a record past the limit.
    crate::setfile::MOST_VALUES.with(|m| m.set(0));
    let n = h.doc().osc.analog.len();
    assert_eq!(click(&mut h), (false, false));
    assert_eq!(h.doc().osc.analog.len(), n + 1);
    h.app.undo();
    let all: Vec<ChanKey> = crate::chandlg::rows(h.doc());
    h.app.duplicate_channels(0, &all);
    assert_eq!(click(&mut h), (true, true), "off, and the menu stays");
    assert_eq!(h.doc().osc.analog.len(), 2 * n);
}

/// The centre of the first text `label` drawn last frame.
fn text_at(h: &Harness, label: &str) -> Option<Pos2> {
    h.shapes.iter().find_map(|c| if let Shape::Text(t) = &c.shape { (t.galley.text() == label).then(|| t.pos + t.galley.rect.center().to_vec2()) } else { None })
}

/// Right-click a stats row whose channel the vector flag is enabled for, so the menu is about it.
fn open_channel_menu(h: &mut Harness) -> usize {
    for li in 0..h.rows() {
        let at = h.row(li);
        h.button(at, egui::PointerButton::Secondary);
        if h.doc().selected_analog().len() == 1 && h.doc().flag_state(ChanFlag::OnVector).enabled {
            return li;
        }
        h.frame(vec![event::key(egui::Key::Escape)]);
    }
    panic!("no analog channel the vector flag is enabled for");
}

/// #426: with several diagrams of one type «Відображати на … діаграмі» is a submenu listing every diagram of the
/// type (its name) with its check for the selected channels; a pick changes only that diagram's choice — the first
/// diagram's is the record's flag, a copy's its own — and a copy's pick leaves the record unmodified.
#[test]
fn several_diagrams_make_the_show_on_item_a_submenu() {
    for lang in ["uk", "en"] {
        let _g = crate::i18n::isolate();
        assert!(crate::i18n::set_language(lang));
        let mut h = Harness::new();
        let copy = h.app.add_copy(crate::app::Pane::Vector);
        let li = open_channel_menu(&mut h);
        let name = h.doc().osc.analog[match h.app.active_doc().unwrap().selected_analog()[..] {
            [i] => i,
            _ => panic!("one channel selected"),
        }]
        .id
        .clone();
        let serial = h.doc().serial;
        let (first, second) = (crate::views::pane_name(crate::app::PaneId::VECTOR), crate::views::pane_name(copy));
        let label = tr("cmenu-on-vector");
        // The other two types have one diagram: still one item.
        assert!(text_at(&h, &tr("cmenu-on-circle")).is_some() && text_at(&h, &first).is_none(), "{lang}: the list is closed");
        let parent = text_at(&h, &label).unwrap_or_else(|| panic!("{lang}: the item"));
        let shown = |h: &Harness| h.shapes.iter().filter(|c| matches!(&c.shape, Shape::Text(t) if t.galley.text() == "•" || t.galley.text() == "✓")).count();
        // Hovering the item opens the list: both diagrams by name, none checked yet.
        for _ in 0..3 {
            h.frame(vec![egui::Event::PointerMoved(parent)]);
        }
        let (a, b) = (text_at(&h, &first).unwrap_or_else(|| panic!("{lang}: {first} listed")), text_at(&h, &second).unwrap_or_else(|| panic!("{lang}: {second} listed")));
        assert!(b.y > a.y, "{lang}: in order");
        let flag0 = h.doc().chans[match h.app.active_doc().unwrap().selected_analog()[..] { [i] => i, _ => unreachable!() }].on_vector;
        assert_eq!(shown(&h), usize::from(flag0), "{lang}: the first's check is the record's flag, the copy's is clear");
        let modified = h.doc().set.modified;
        // Pick the copy: only its own choice, the record's flag and modified mark stay.
        h.frame(vec![egui::Event::PointerMoved(b)]);
        h.button(b, egui::PointerButton::Primary);
        assert!(h.app.lane_menu.is_none(), "{lang}: picked and closed");
        assert!(h.app.insts[copy].chans[&serial].on[&name], "{lang}: the copy shows it");
        assert_eq!(h.doc().chans[match h.app.active_doc().unwrap().selected_analog()[..] { [i] => i, _ => unreachable!() }].on_vector, flag0, "{lang}: the record's flag is the first's");
        assert_eq!(h.doc().set.modified, modified, "{lang}: nothing marked modified");
        // Open again: the copy's row is checked now.
        let at = h.row(li);
        h.button(at, egui::PointerButton::Secondary);
        let parent = text_at(&h, &label).unwrap();
        for _ in 0..3 {
            h.frame(vec![egui::Event::PointerMoved(parent)]);
        }
        let b = text_at(&h, &second).unwrap();
        let checks: Vec<Pos2> = h.shapes.iter().filter_map(|c| if let Shape::Text(t) = &c.shape { (t.galley.text() == "✓").then_some(t.pos) } else { None }).collect();
        assert!(checks.iter().any(|p| (p.y - b.y).abs() < 12.0), "{lang}: the copy's row has its check");
        // Pick the first: the record's flag flips, the copy keeps its choice.
        let a = text_at(&h, &first).unwrap();
        h.frame(vec![egui::Event::PointerMoved(a)]);
        h.button(a, egui::PointerButton::Primary);
        assert_eq!(h.doc().chans[match h.app.active_doc().unwrap().selected_analog()[..] { [i] => i, _ => unreachable!() }].on_vector, !flag0, "{lang}: the first diagram is the record's flag");
        assert!(h.app.insts[copy].chans[&serial].on[&name], "{lang}: the copy is untouched");
        // A second pick on the copy turns it off again.
        let at = h.row(li);
        h.button(at, egui::PointerButton::Secondary);
        let parent = text_at(&h, &label).unwrap();
        for _ in 0..3 {
            h.frame(vec![egui::Event::PointerMoved(parent)]);
        }
        let b = text_at(&h, &second).unwrap();
        h.frame(vec![egui::Event::PointerMoved(b)]);
        h.button(b, egui::PointerButton::Primary);
        assert!(!h.app.insts[copy].chans[&serial].on[&name], "{lang}");
    }
}

/// #453: «Назва» is a submenu of three toggles just before «Колір назви…»; a pick acts on every selected channel
/// (a discrete one too), checks the row while all of them have it, and is one undo step; a second pick clears it.
#[test]
fn the_name_submenu_formats_every_selected_channel() {
    for lang in ["uk", "en"] {
        let _g = crate::i18n::isolate();
        assert!(crate::i18n::set_language(lang));
        let mut h = Harness::new();
        let li = open_channel_menu(&mut h);
        let i = selected(&h);
        let others = [ChanKey::Analog(if i == 0 { 1 } else { 0 }), ChanKey::Digital(0)];
        h.app.active_doc_mut().unwrap().selection.extend(others);
        h.frame(vec![]);
        let parent = text_at(&h, &tr("cmenu-name")).unwrap_or_else(|| panic!("{lang}: the item"));
        let colour = text_at(&h, &tr("cmenu-name-color")).expect("the colour item");
        assert!(parent.y < colour.y, "{lang}: before the name colour");
        assert!(text_at(&h, &tr("cmenu-name-bold")).is_none(), "{lang}: closed");
        for _ in 0..3 {
            h.frame(vec![egui::Event::PointerMoved(parent)]);
        }
        let bold = text_at(&h, &tr("cmenu-name-bold")).unwrap_or_else(|| panic!("{lang}: listed"));
        let (it, un) = (text_at(&h, &tr("cmenu-name-italic")).unwrap(), text_at(&h, &tr("cmenu-name-underline")).unwrap());
        assert!(bold.y < it.y && it.y < un.y, "{lang}: bold, italic, underline");
        let undo0 = h.doc().undo.len();
        h.frame(vec![egui::Event::PointerMoved(bold)]);
        h.button(bold, egui::PointerButton::Primary);
        assert!(h.app.lane_menu.is_none(), "{lang}: picked and closed");
        let keys = [ChanKey::Analog(i), others[0], others[1]];
        assert!(keys.iter().all(|&k| h.doc().name_style_of(k).bold), "{lang}: every selected channel");
        assert_eq!(h.doc().undo.len(), undo0 + 1, "{lang}: one step");
        // Open again (the selection kept): the row is checked; a pick clears it on all.
        let at = h.row(li);
        h.button(at, egui::PointerButton::Secondary);
        h.app.active_doc_mut().unwrap().selection.extend(others);
        h.frame(vec![]);
        let parent = text_at(&h, &tr("cmenu-name")).unwrap();
        for _ in 0..3 {
            h.frame(vec![egui::Event::PointerMoved(parent)]);
        }
        let bold = text_at(&h, &tr("cmenu-name-bold")).unwrap();
        let checks: Vec<Pos2> = h.shapes.iter().filter_map(|c| if let Shape::Text(t) = &c.shape { (t.galley.text() == "✓").then_some(t.pos) } else { None }).collect();
        assert!(checks.iter().any(|p| (p.y - bold.y).abs() < 12.0), "{lang}: bold checked");
        h.frame(vec![egui::Event::PointerMoved(bold)]);
        h.button(bold, egui::PointerButton::Primary);
        assert!(keys.iter().all(|&k| !h.doc().name_style_of(k).bold), "{lang}: cleared on all");
        h.app.dispatch(Command::Undo);
        assert!(keys.iter().all(|&k| h.doc().name_style_of(k).bold), "{lang}: the clear undone");
    }
}

/// #426: with one diagram of the type the item stays one item (no list, the record's flag).
#[test]
fn one_diagram_keeps_the_show_on_item_single() {
    let _g = crate::i18n::isolate();
    let mut h = Harness::new();
    open_channel_menu(&mut h);
    let parent = text_at(&h, &tr("cmenu-on-vector")).unwrap();
    for _ in 0..3 {
        h.frame(vec![egui::Event::PointerMoved(parent)]);
    }
    assert!(text_at(&h, &crate::views::pane_name(crate::app::PaneId::VECTOR)).is_none(), "no list");
    let before = h.doc().chans[h.doc().selected_analog()[0]].on_vector;
    h.button(parent, egui::PointerButton::Primary);
    assert_ne!(h.doc().chans[h.doc().selected_analog()[0]].on_vector, before);
}

/// Review of #426, Minor 2: the submenu takes a Win32 popup's keys, as `popmenu`'s submenus do: → on its item
/// goes in with its first row hot, ↓ moves within it, ← goes back out and closes it, Enter on the item goes in
/// too, Esc goes back out first (the menu stays) and a second Esc closes the menu. The menu's own rows keep their
/// count whether it is open or not; Enter in it picks its hot row.
#[test]
fn the_submenu_takes_the_popup_keys() {
    use egui::Key::{ArrowDown, ArrowLeft, ArrowRight, ArrowUp, Enter, Escape};
    let _g = crate::i18n::isolate();
    let mut h = Harness::new();
    let copy = h.app.add_copy(crate::app::Pane::Vector);
    let second = crate::views::pane_name(copy);
    open_channel_menu(&mut h);
    let (i, serial) = (selected(&h), h.doc().serial);
    let name = h.doc().osc.analog[i].id.clone();
    let rows = keys(&h).enabled.len();
    // ↓ ↓: the vector item, the menu's second row; its list stays closed until a key opens it.
    key(&mut h, ArrowDown);
    key(&mut h, ArrowDown);
    assert_eq!((keys(&h).hot, keys(&h).in_sub), (Some(1), false));
    assert!(text_at(&h, &second).is_none());
    key(&mut h, ArrowRight);
    assert_eq!((keys(&h).in_sub, keys(&h).sub_hot), (true, Some(0)), "→: in, the first row hot");
    assert!(text_at(&h, &second).is_some(), "the list shows");
    assert_eq!(keys(&h).enabled.len(), rows, "its rows are not the menu's");
    key(&mut h, ArrowDown);
    assert_eq!((keys(&h).sub_hot, keys(&h).hot), (Some(1), Some(1)), "↓ in the list; the item stays hot");
    key(&mut h, ArrowLeft);
    assert!(!keys(&h).in_sub && text_at(&h, &second).is_none(), "←: out, closed");
    key(&mut h, ArrowDown);
    assert_eq!(keys(&h).hot, Some(2), "the menu's rows as before");
    key(&mut h, ArrowUp);
    key(&mut h, Enter);
    assert_eq!((keys(&h).in_sub, keys(&h).sub_hot), (true, Some(0)), "Enter on the item: in");
    key(&mut h, Escape);
    assert!(!keys(&h).in_sub && h.app.lane_menu.is_some(), "Esc: out of the list, the menu stays");
    key(&mut h, Escape);
    assert!(h.app.lane_menu.is_none(), "a second Esc closes the menu");
    // Picked by the keys: the copy's row.
    let flag = h.doc().chans[i].on_vector;
    open_channel_menu(&mut h);
    for k in [ArrowDown, ArrowDown, ArrowRight, ArrowDown, Enter] {
        key(&mut h, k);
    }
    assert!(h.app.lane_menu.is_none(), "picked and closed");
    assert!(h.app.insts[copy].chans[&serial].on[&name], "the copy's row picked");
    assert_eq!(h.doc().chans[i].on_vector, flag, "not the record's");
}

/// Review of #426, Minor 3: the submenu's window is forgotten when its menu closes by a press outside, and a menu
/// never reads another menu's: a press where an old submenu was closes the new menu.
#[test]
fn a_closed_menus_submenu_is_forgotten() {
    let _g = crate::i18n::isolate();
    let mut h = Harness::new();
    h.app.add_copy(crate::app::Pane::Vector);
    let li = open_channel_menu(&mut h);
    // The pointer rests far away; the keys open the list (no pointer move closes it).
    let far = Pos2::new(SCREEN.x - 20.0, SCREEN.y / 2.0);
    h.frame(vec![egui::Event::PointerMoved(far)]);
    for k in [egui::Key::ArrowDown, egui::Key::ArrowDown, egui::Key::ArrowRight] {
        key(&mut h, k);
    }
    let (old, sub) = h.ctx.data(|d| d.get_temp::<(u64, Rect)>(sub_rect_id())).expect("the open list's window");
    // A press there closes the menu and forgets the list.
    let ev = |pressed| event::primary(far, pressed);
    h.frame(vec![ev(true)]);
    h.frame(vec![ev(false)]);
    h.frame(vec![]);
    assert!(h.app.lane_menu.is_none());
    assert!(h.ctx.data(|d| d.get_temp::<(u64, Rect)>(sub_rect_id())).is_none(), "forgotten");
    // An old menu's list left behind: the next menu does not take it for its own.
    h.ctx.data_mut(|d| d.insert_temp(sub_rect_id(), (old, sub)));
    h.button(h.row(li), egui::PointerButton::Secondary);
    assert!(h.app.lane_menu.is_some_and(|m| m.serial != old));
    assert!(!h.menu_rect().contains(sub.center()));
    h.button(sub.center(), egui::PointerButton::Primary);
    assert!(h.app.lane_menu.is_none(), "a press where the old list was is outside the new menu");
}

/// #426 (further answers): after №1 closes the submenu lists the renumbered diagrams — «… діаграма» is the former
/// №2, its check the record's flag (its choice handed over), «… 2» the former №3 — and a pick on «… 2» changes
/// the former №3's choice only.
#[test]
fn the_submenu_follows_a_renumber() {
    use crate::app::{Pane, PaneId};
    for lang in ["uk", "en"] {
        let _g = crate::i18n::isolate();
        assert!(crate::i18n::set_language(lang));
        let mut h = Harness::new();
        let (v2, v3) = (h.app.add_copy(Pane::Vector), h.app.add_copy(Pane::Vector));
        let li = open_channel_menu(&mut h);
        key(&mut h, egui::Key::Escape);
        let (i, serial, ai) = (selected(&h), h.doc().serial, h.app.active.unwrap());
        let name = h.doc().osc.analog[i].id.clone();
        let u3 = h.app.insts[v3].uid;
        // №1 (the record) does not show the channel, №2 does, №3 does not.
        h.app.docs[ai].chans[i].on_vector = false;
        h.app.toggle_copy_flag(ai, v2);
        h.app.docs[ai].set.modified = false;
        h.app.remove_diagram(PaneId::VECTOR);
        assert!(h.doc().chans[i].on_vector && h.doc().set.modified, "{lang}: №2's choice is the record's now");
        h.button(h.row(li), egui::PointerButton::Secondary);
        let parent = text_at(&h, &tr("cmenu-on-vector")).unwrap();
        for _ in 0..3 {
            h.frame(vec![egui::Event::PointerMoved(parent)]);
        }
        let (one, two) = (crate::views::pane_name(PaneId::VECTOR), crate::views::pane_name(v2));
        assert!(text_at(&h, &crate::views::pane_name(v3)).is_none(), "{lang}: two rows, no «… 3»");
        let (a, b) = (text_at(&h, &one).expect("№1 listed"), text_at(&h, &two).expect("№2 listed"));
        let checks: Vec<Pos2> = h.shapes.iter().filter_map(|c| if let Shape::Text(t) = &c.shape { (t.galley.text() == "✓").then_some(t.pos) } else { None }).collect();
        assert!(checks.len() == 1 && (checks[0].y - a.y).abs() < 12.0, "{lang}: only №1's row checked");
        h.frame(vec![egui::Event::PointerMoved(b)]);
        h.button(b, egui::PointerButton::Primary);
        assert_eq!(h.app.insts[v2].uid, u3, "{lang}");
        assert!(h.app.insts[v2].chans[&serial].on[&name], "{lang}: the former №3 shows it now");
        assert!(h.doc().chans[i].on_vector, "{lang}: the record's flag stays");
    }
}

/// User report: the menu was never about the top row, and its subject
/// shifted while the mouse moved over the menu.
#[test]
fn menu_subject_is_the_right_clicked_row_and_stays_while_the_mouse_moves() {
    let mut h = Harness::new();
    let top = h.row(0);
    h.button(top, egui::PointerButton::Secondary);
    let menu = h.app.lane_menu.expect("right-click on the stats panel opens the channel menu");
    assert_eq!(menu.kind, LaneMenuKind::Channels);
    let want = std::collections::BTreeSet::from([ChanKey::Analog(0)]);
    assert_eq!(h.app.active_doc().unwrap().selection, want, "the top row is the subject");
    // Wander over the menu, then over other rows and the plot.
    for p in [top + Vec2::new(30.0, 40.0), h.row(3), Pos2::new(600.0, 300.0), h.row(h.rows() - 1)] {
        h.frame(vec![egui::Event::PointerMoved(p)]);
    }
    assert_eq!(h.app.lane_menu, Some(menu), "same menu, same subject");
    assert_eq!(h.app.active_doc().unwrap().selection, want);
}

/// User report: opened low in the view the menu became long and a few
/// characters wide, and stayed so until the program was restarted.
#[test]
fn menu_is_sized_to_its_items_on_every_opening() {
    // Reference: the channel menu opened on a fresh context.
    let mut fresh = Harness::new();
    let r = fresh.row(0);
    fresh.button(r, egui::PointerButton::Secondary);
    let reference = fresh.menu_rect();
    assert!(reference.width() > 250.0, "items are not wrapped: {reference:?}");

    // Open small menus low in the view first (the time ruler under the last lane, the last row, the left of the
    // ruler), dismissing each. (Below the ruler nothing opens.)
    let mut h = Harness::new();
    let last = h.row(h.rows() - 1);
    for p in [Pos2::new(600.0, last.y + 40.0), last, Pos2::new(40.0, last.y + 40.0)] {
        h.button(p, egui::PointerButton::Secondary);
        assert!(h.app.lane_menu.is_some(), "no menu at {p:?} (rows {}, geometry {:?})", h.rows(), h.plot_bottom());
        h.frame(vec![event::key(egui::Key::Escape)]);
        assert!(h.app.lane_menu.is_none(), "Escape closes the menu");
        // egui still treats the closed popup as on top for the next frame.
        h.frame(vec![]);
    }
    let r = h.row(0);
    h.button(r, egui::PointerButton::Secondary);
    let rect = h.menu_rect();
    assert!((rect.width() - reference.width()).abs() < 1.0, "{rect:?} vs fresh {reference:?}");
    assert!((rect.height() - reference.height()).abs() < 1.0, "{rect:?} vs fresh {reference:?}");
}

/// #628: «Приховати» hides every selected channel, whatever its kind, with the combined lane it is in, and takes it out
/// of the selection, one undo step (#655). A selected time axis has a command of its own.
#[test]
fn the_menus_hide_takes_every_selected_channel_of_any_kind() {
    let (a0, a1, a2, x, y, d0) = (ChanKey::Analog(0), ChanKey::Analog(1), ChanKey::Analog(2), ChanKey::Computed(0), ChanKey::Computed(1), ChanKey::Digital(0));
    let (pa, pd) = (ChanKey::Computed(2), ChanKey::Computed(3));
    let mut failed = Vec::new();
    for (selected, gone) in [
        (vec![d0], vec![d0]),
        (vec![x], vec![x]),
        (vec![a0], vec![a0]),
        // Combined: a1 and y.
        (vec![y], vec![a1, y]),
        (vec![a1], vec![a1, y]),
        (vec![pa], vec![pa]),
        (vec![pd], vec![pd]),
        (vec![a2, x, d0, pd], vec![a2, x, d0, pd]),
    ] {
        let mut app = demo_app();
        app.append_computed(&[("X".into(), "Ua*2".into()), ("Y".into(), "Ub*2".into())]).unwrap();
        app.active_doc_mut().unwrap().selection = [a0, d0].into();
        app.copy_channels_for_merge();
        app.paste_channels_for_merge();
        let d = app.active_doc_mut().unwrap();
        assert!(!d.pending_digital(2) && d.pending_digital(3));
        let g = d.osc.analog[1].unit.clone();
        d.computed[1].unit = g;
        d.selection = [a1, y].into();
        assert!(d.combine_selected());
        let axis = ChanKey::Axis(d.add_axis("t", TimeUnit::Milli, crate::timeaxis::AxisZero::Start, false));
        let all = |d: &Doc| -> Vec<ChanKey> { lane_layout(d).iter().flat_map(|r| if r.members.is_empty() { vec![r.key] } else { r.members.clone() }).collect() };
        let (before, steps) = (all(d), d.undo.len());
        d.selection = selected.iter().copied().chain([axis]).collect();
        app.run_menu_cmd(0, MenuCmd::Hide);
        let d = app.active_doc().unwrap();
        let want: Vec<ChanKey> = before.iter().copied().filter(|k| !gone.contains(k)).collect();
        if all(d) != want || d.selection != [axis].into() || d.undo.len() != steps + 1 {
            failed.push((selected, all(d), d.selection.clone()));
        }
    }
    assert!(failed.is_empty(), "(selected, still there, still selected): {failed:#?}");
}

/// #628: an item of the channel menu that does nothing to what is selected is off. (By the keyboard's list of the
/// menu's rows.)
#[test]
fn the_channel_menus_items_are_off_where_they_do_nothing() {
    let on = |h: &Harness, first: &str, n: usize| -> Vec<bool> {
        let k: MenuKeys = h.ctx.data(|d| d.get_temp(menu_keys_id())).unwrap_or_default();
        let of = ["cmenu-on-freq", "cmenu-on-vector", "cmenu-on-circle", "cmenu-adc", "cmenu-hide", "cmenu-instant", "cmenu-rms", "cmenu-h1", "cmenu-invert", "cmenu-remove-dc", "cmenu-reset-zoom"];
        let at = of.iter().position(|&r| r == first).unwrap();
        k.enabled[at..at + n].to_vec()
    };
    let open_with = |kind: &str, copies: usize| {
        let mut h = Harness::new();
        (0..copies).for_each(|_| h.app.dispatch(Command::AddCopy(crate::app::Pane::Vector)));
        h.app.append_computed(&[("X".into(), "Ua*2".into())]).unwrap();
        h.idle(2);
        let li = lane_layout(h.doc()).iter().position(|r| match r.key {
            ChanKey::Analog(_) => kind == "analog",
            ChanKey::Computed(_) => kind == "computed",
            _ => kind == "discrete",
        });
        let at = Pos2::new(60.0, border_y(&h, li.unwrap()) - 20.0);
        h.button(at, egui::PointerButton::Secondary);
        h.idle(2);
        assert_eq!(h.app.lane_menu.map(|m| m.kind), Some(LaneMenuKind::Channels), "{kind}");
        h
    };
    let open = |kind: &str| open_with(kind, 0);
    for (kind, curves, adc) in [("analog", true, true), ("computed", true, false), ("discrete", false, false)] {
        let h = open(kind);
        assert_eq!(on(&h, "cmenu-on-freq", 1), [curves], "{kind}: on the frequency diagram");
        assert_eq!(on(&h, "cmenu-adc", 1), [adc], "{kind}: ADC counts");
        assert_eq!(on(&h, "cmenu-hide", 1), [true], "{kind}: hide");
        assert_eq!(on(&h, "cmenu-instant", 3), [curves; 3], "{kind}: the value modes");
        assert_eq!(on(&h, "cmenu-invert", 3), [true, curves, curves], "{kind}: invert, remove the DC, the first size");
        if !curves {
            assert_eq!(on(&h, "cmenu-on-vector", 2), [false; 2], "{kind}: on the other diagrams");
        }
        // The list of several diagrams of a type.
        let h = open_with(kind, 1);
        let k: MenuKeys = h.ctx.data(|d| d.get_temp(menu_keys_id())).unwrap_or_default();
        assert_eq!(k.subs.iter().find(|s| s.1 == 1).map(|s| s.2), Some(curves), "{kind}: the vector diagrams");
    }
}

/// #23: the lane menu's picks that reach the refresh-all (the plot-colour dialog aside) — the flags,
/// the value modes, DiffBand and Split — clear a stale circle / vector flag.
#[test]
fn lane_menu_picks_end_in_the_refresh_all() {
    let picks: [(&str, MenuCmd); 4] = [
        ("flag", MenuCmd::Flag(ChanFlag::OnFreq)),
        ("mode", MenuCmd::Mode(ValueMode::Rms)),
        ("diff band", MenuCmd::DiffBand),
        ("split", MenuCmd::Split),
    ];
    for (what, cmd) in picks {
        let mut app = demo_app();
        let d = app.active_doc_mut().unwrap();
        d.selection = std::collections::BTreeSet::from([ChanKey::Analog(1)]);
        crate::app::stale_flags::make(&mut app);
        assert!(crate::app::stale_flags::is_stale(&app), "{what}");
        app.run_menu_cmd(0, cmd);
        assert!(crate::app::stale_flags::swept(&app), "{what}");
    }
}

/// The combine ends in the refresh-all once it has combined; a refused one does not.
#[test]
fn combining_lanes_ends_in_the_refresh_all() {
    let mut app = demo_app();
    app.active_doc_mut().unwrap().selection = std::collections::BTreeSet::from([ChanKey::Analog(0), ChanKey::Analog(1)]);
    crate::app::stale_flags::make(&mut app);
    app.active_doc_mut().unwrap().osc.analog[1].unit = "Hz".into();
    assert!(app.active_doc().unwrap().can_combine());
    app.run_menu_cmd(0, MenuCmd::Combine);
    let d = app.active_doc().unwrap();
    assert!(d.group_of(ChanKey::Analog(0)).is_some(), "combined");
    assert!(crate::app::stale_flags::swept(&app));
    // So do its undo and its redo.
    for command in [Command::Undo, Command::Redo] {
        crate::app::stale_flags::make(&mut app);
        app.dispatch(command);
        assert!(crate::app::stale_flags::swept(&app));
    }
    // Refused for different rates: nothing changes, no refresh.
    let mut app = demo_app();
    let d = app.active_doc_mut().unwrap();
    d.osc.analog[0].unit = "Hz".into();
    d.osc.analog[1].unit = "Hz".into();
    d.osc.analog[1].own_rate = 1234.5;
    d.selection = std::collections::BTreeSet::from([ChanKey::Analog(0), ChanKey::Analog(1)]);
    d.chans[0].on_circle = true;
    app.run_menu_cmd(0, MenuCmd::Combine);
    assert!(app.active_doc().unwrap().chans[0].on_circle, "a refused combine stops before the refresh");
}

/// A right click on an added time axis, in the panel or in the plot, selects it and opens its menu; no visor moves.
#[test]
fn a_right_click_on_an_added_axis_opens_its_menu_and_moves_no_visor() {
    let (mut h, x) = with_axis();
    let Lane::Axis(id) = x else { unreachable!() };
    let y = border_y(&h, 1) - 30.0;
    for px in [60.0, 700.0] {
        h.app.active_doc_mut().unwrap().selection = [ChanKey::Analog(1)].into();
        h.button(Pos2::new(px, y), egui::PointerButton::Secondary);
        assert_eq!(h.app.lane_menu.map(|m| m.kind), Some(LaneMenuKind::Axis(id)), "at {px}");
        assert_eq!(h.doc().selection, [x].into());
        assert_eq!((h.doc().v_shown, h.doc().aux_cursor), ([false; 3], 0));
        h.frame(vec![event::key(egui::Key::Escape)]);
        h.idle(2);
        assert!(h.app.lane_menu.is_none());
    }
    // The next lane's plot takes the press as before; so does the left button over the axis.
    h.button(Pos2::new(700.0, border_y(&h, 2) - 30.0), egui::PointerButton::Secondary);
    assert!(h.app.lane_menu.is_none() && h.doc().v_shown == [false, true, false]);
    h.button(Pos2::new(600.0, y), egui::PointerButton::Primary);
    assert_eq!(h.doc().v_shown, [true, true, false]);
}

/// The «0» of an axis that counts from a visor stands beside the visor's line, which would go through it: to the right,
/// at the plot's right edge to the left. While the visor is not shown it is centred on its tick, as every value.
#[test]
fn the_zero_of_a_visors_axis_stands_beside_the_visors_line() {
    let (mut h, x) = with_axis();
    let Lane::Axis(id) = x else { unreachable!() };
    let zero = format!("0 {}", tr("unit-ms"));
    let client = h.app.geo.view_rects.unwrap().1;
    for v in 0..3 {
        let d = h.app.active_doc_mut().unwrap();
        (d.xscale, d.first, d.v_shown) = (Some(0.25), 0, [false; 3]);
        // Apart: visor 2 on visor 1's place takes visor 3's pen.
        (d.main_cursor, d.aux_cursor, d.v3_cursor) = (0, 0, 0);
        d.v_shown[v] = true;
        d.set_axis_zero(id, crate::timeaxis::AxisZero::Visor(v));
        // In the middle, and ten points from the right edge.
        let left = client.left() + h.app.geo.view_left;
        let last = ((client.right() - 10.0 - left) / 6.25) as usize;
        for (k, right) in [(40, true), (last, false)] {
            let d = h.app.active_doc_mut().unwrap();
            *[&mut d.main_cursor, &mut d.aux_cursor, &mut d.v3_cursor][v] = k;
            h.idle(2);
            let line = h.shapes.iter().find_map(|c| match &c.shape {
                egui::Shape::LineSegment { points, stroke } if stroke.color == eframe::epaint::ColorMode::Solid(crate::theme::VISOR[v]) && points[0].x == points[1].x => Some(points[0].x),
                _ => None,
            });
            let line = line.expect("the visor's line");
            let row = border_y(&h, 1) - 64.0..border_y(&h, 1);
            let label = |h: &Harness| h.shapes.iter().find_map(|c| if let egui::Shape::Text(t) = &c.shape { (t.galley.text() == zero && row.contains(&t.pos.y)).then(|| t.galley.rect.translate(t.pos.to_vec2())) } else { None }).expect("the zero's label");
            let r = label(&h);
            let gap = if right { r.left() - line } else { line - r.right() };
            assert!((1.0..8.0).contains(&gap), "visor {v} at {k}: the line at {line}, the label {r:?}");
            assert!(r.right() <= client.right());
            if right {
                h.app.active_doc_mut().unwrap().toggle_vizir(v, 1000.0, 100.0);
                h.idle(2);
                assert!((label(&h).center().x - line).abs() <= 1.0);
                h.app.active_doc_mut().unwrap().toggle_vizir(v, 1000.0, 100.0);
            }
        }
    }
}

/// The menu's commands, each one undo step; the unit and the zero it has already are none.
#[test]
fn the_added_axis_menu_sets_its_unit_and_zero_and_renames_hides_and_deletes_it() {
    use crate::timeaxis::AxisZero;
    let (mut h, x) = with_axis();
    let Lane::Axis(id) = x else { unreachable!() };
    let run = |h: &mut Harness, c: AxisCmd| h.app.run_menu_cmd(0, MenuCmd::Axis(id, c));
    run(&mut h, AxisCmd::Unit(TimeUnit::Milli));
    run(&mut h, AxisCmd::Zero(AxisZero::Start));
    assert!(h.doc().undo.is_empty());
    run(&mut h, AxisCmd::Unit(TimeUnit::Sec));
    run(&mut h, AxisCmd::Zero(AxisZero::Visor(2)));
    let a = h.doc().axis(id).unwrap();
    assert_eq!((a.unit, a.zero), (TimeUnit::Sec, AxisZero::Visor(2)));
    run(&mut h, AxisCmd::Rename);
    let mut st = h.app.dlg.axis_name.take().expect("the dialog");
    assert_eq!((st.id, st.text.as_str()), (id, "Axis"));
    // A blank name is refused; Enter then renames.
    for (text, open) in [("  ", true), (" Second ", false)] {
        st.text = text.into();
        h.app.dlg.axis_name = Some(st.clone());
        let (ctx, raw) = (h.ctx.clone(), egui::RawInput { events: vec![event::key(egui::Key::Enter)], ..Default::default() });
        let _ = ctx.run(raw, |ctx| h.app.axis_name_window(ctx));
        assert_eq!(h.app.dlg.axis_name.is_some(), open, "{text:?}");
    }
    assert_eq!(h.doc().axis(id).unwrap().name, "Second");
    run(&mut h, AxisCmd::Hide);
    assert!(!lane_layout(h.doc()).iter().any(|r| r.key == x));
    run(&mut h, AxisCmd::Delete);
    assert!(h.doc().axes.is_empty());
    assert_eq!(h.doc().undo.len(), 5);
    // The menu of an axis that has gone closes.
    let doc = h.doc().serial;
    h.app.lane_menu = Some(LaneMenu { serial: 99, doc, pos: Pos2::new(300.0, 300.0), kind: LaneMenuKind::Axis(id) });
    h.idle(1);
    assert!(h.app.lane_menu.is_none());
}

/// No comment, level line or horizontal visor stands on an added time axis.
#[test]
fn an_added_axis_takes_no_comment_level_or_horizontal_visor() {
    let (mut h, _) = with_axis();
    h.app.active_doc_mut().unwrap().path = None;
    let y = border_y(&h, 1) - 30.0;
    for mode in [2, 3] {
        h.app.active_doc_mut().unwrap().comment_mode = mode;
        h.button(Pos2::new(700.0, y), egui::PointerButton::Primary);
        assert!(h.doc().marks.is_empty(), "tool {mode}");
    }
    // An area drawn from the next lane over the axis stays on the channels.
    h.app.active_doc_mut().unwrap().comment_mode = 3;
    let from = Pos2::new(700.0, border_y(&h, 2) - 30.0);
    h.frame(vec![egui::Event::PointerMoved(from), event::primary(from, true)]);
    h.frame(vec![egui::Event::PointerMoved(Pos2::new(800.0, y))]);
    h.frame(vec![event::primary(Pos2::new(800.0, y), false)]);
    h.idle(1);
    let areas: Vec<_> = h.doc().marks.iter().filter_map(|c| if let MarkKind::Interval { a: crate::marks::End { chan: chan_from, .. }, b: crate::marks::End { chan: chan_to, .. }, .. } = c.kind { Some((chan_from, chan_to)) } else { None }).collect();
    assert_eq!(areas, [(ChanKey::Analog(1), ChanKey::Analog(1))]);
    h.app.active_doc_mut().unwrap().comment_mode = 0;
    h.held = egui::Modifiers::SHIFT;
    h.button(Pos2::new(900.0, y), egui::PointerButton::Primary);
    assert!(h.doc().hviz.iter().all(|v| !v.shown && v.chan.is_none()));
}
