//! Tests of the lanes' context menus.

use super::*;
use super::harness::*;
use crate::app::Command;
use crate::testkit::{demo_app, event};
use crate::app::{NamePart, Pane, PaneId};
use crate::widgets::panel::{self, Act, Cell, PanelRow, State};

/// The centre of the text `label` drawn last frame in the open menu or its list.
fn text_at(h: &Harness, label: &str) -> Option<Pos2> {
    let id = lane_menu_id(h.app.lane_menu?.serial);
    let parts: Vec<Rect> = [id, panel::sub_area(id)].into_iter().filter_map(|id| h.ctx.memory(|m| m.area_rect(id))).collect();
    // (The last one: the menu is over the lanes, whose markers have the same texts.)
    h.shapes.iter().rev().find_map(|c| if let Shape::Text(t) = &c.shape { (t.galley.text() == label).then(|| t.pos + t.galley.rect.center().to_vec2()).filter(|&p| parts.iter().any(|r| r.contains(p))) } else { None })
}

fn press(h: &mut Harness, label: &str) {
    let at = text_at(h, label).unwrap_or_else(|| panic!("{label} is in the menu"));
    h.button(at, egui::PointerButton::Primary);
}

fn rows(h: &Harness) -> Vec<PanelRow<MenuCmd>> {
    h.app.lane_menu_rows(h.app.active.unwrap(), h.app.lane_menu.expect("a menu is open").kind)
}

/// The open menu in words, a line a row: a button's state before its text (`+` all, `~` some), `>` after one with a list;
/// grey ones in brackets; an item's grey text after a bar.
fn told(h: &Harness) -> Vec<String> {
    let off = |on: bool, t: String| if on { t } else { format!("({t})") };
    let cell = |c: &Cell<MenuCmd>| off(c.on, format!("{}{}{}", match c.state { State::All => "+", State::Some => "~", State::None => "" }, c.label, if matches!(c.act, Act::Open(_)) { ">" } else { "" }));
    rows(h)
        .iter()
        .map(|r| match r {
            PanelRow::Buttons { caption, cells } => format!("{caption}: {}", cells.iter().map(cell).collect::<Vec<_>>().join(" ")),
            PanelRow::Item(i) => off(i.on, if i.note.is_empty() { i.label.clone() } else { format!("{}|{}", i.label, i.note) }),
            PanelRow::Sep => "-".into(),
            _ => panic!("no such row in this menu"),
        })
        .collect()
}

/// A record with a channel of every kind (#644): file ones, two formula ones over them, a pasted analog and a pasted discrete
/// one, three discrete ones; nothing selected.
fn of_every_kind() -> Harness {
    crate::dpi::set(96);
    let mut h = with_axis().0;
    h.app.append_computed(&[("X".into(), "Ua*2".into()), ("Y".into(), "Ub*2".into())]).unwrap();
    h.app.active_doc_mut().unwrap().selection = [ChanKey::Analog(4), ChanKey::Digital(0)].into();
    h.app.copy_channels_for_merge();
    h.app.active_doc_mut().unwrap().selection.clear();
    h.app.paste_channels_for_merge();
    let d = h.app.active_doc_mut().unwrap();
    assert!(!d.pending_digital(2) && d.pending_digital(3));
    for j in 0..2 {
        d.computed[j].unit = d.osc.analog[j].unit.clone();
    }
    h
}

const PASTED: ChanKey = ChanKey::Computed(2);
const PASTED_DISCRETE: ChanKey = ChanKey::Computed(3);

/// The menu opened by a right click on the lane of the first of `keys`, all of them selected.
fn open_on(h: &mut Harness, keys: &[ChanKey]) {
    let d = h.app.active_doc_mut().unwrap();
    d.selection = keys.iter().copied().collect();
    d.vscroll = 0.0;
    h.idle(1);
    let li = lane_layout(h.doc()).iter().position(|r| r.has(keys[0])).expect("its lane");
    let at = Pos2::new(60.0, border_y(h, li) - 10.0);
    h.button(at, egui::PointerButton::Secondary);
    assert_eq!(h.app.lane_menu.map(|m| m.kind), Some(LaneMenuKind::Channels));
}

fn close(h: &mut Harness) {
    while h.app.lane_menu.is_some() {
        h.frame(vec![event::key(egui::Key::Escape)]);
    }
    h.idle(1);
}

/// What the menu has for a channel of each kind, for several, a combined lane and a selection of both sorts: what is nothing
/// to any of them is not there; what cannot be done now is grey.
#[test]
fn the_channel_menu_has_what_applies_to_the_selected() {
    let _g = crate::i18n::isolate();
    assert!(crate::i18n::set_language("uk"));
    let (a, x, d) = (ChanKey::Analog, ChanKey::Computed, ChanKey::Digital);
    let values = "Значення: +Миттєві RMS DFT -DC −1";
    let adc = "Значення: +Миттєві RMS DFT -DC −1 АЦП";
    let diagrams = "Діаграми: Частотна Векторна (Кругова)";
    let (name, rename, paste) = ("Назва і колір: Ж К П Назва Графік", "Перейменувати…", "(Вставити|Ctrl+V)");
    let (reset, hide, delete) = ("(Повернути до початкового стану)", "Приховати", "Видалити|Delete");
    let kinds: [(&str, Vec<ChanKey>, Vec<&str>); 8] = [
        ("analog", vec![a(0)], vec![adc, diagrams, name, "-", rename, "(Сумістити канали)", "Дублювати", "Копіювати|Ctrl+C", paste, "-", reset, "-", hide, delete]),
        ("formula", vec![x(0)], vec![values, diagrams, name, "-", rename, "(Сумістити канали)", "Дублювати", paste, "-", reset, "-", hide, delete]),
        ("pasted", vec![PASTED], vec![adc, diagrams, name, "-", rename, "(Сумістити канали)", "Дублювати", "Копіювати|Ctrl+C", paste, "-", reset, "-", hide, delete]),
        ("discrete", vec![d(0)], vec![name, "Значення: −1", "-", rename, "Дублювати", "Копіювати|Ctrl+C", paste, "-", hide, delete]),
        ("pasted discrete", vec![PASTED_DISCRETE], vec![name, "Значення: −1", "-", rename, "Дублювати", "Копіювати|Ctrl+C", paste, "-", hide, delete]),
        ("two analog", vec![a(0), a(1)], vec![adc, diagrams, name, "-", "Сумістити канали", "Дублювати (2)", "Копіювати|Ctrl+C", paste, "-", reset, "-", hide, "Видалити (2)|Delete"]),
        ("two discrete", vec![d(0), d(2)], vec![name, "Значення: −1", "-", "Дублювати (2)", "Копіювати|Ctrl+C", paste, "-", hide, "Видалити (2)|Delete"]),
        ("both sorts", vec![a(0), d(1), x(1)], vec![adc, diagrams, name, "-", "(Сумістити канали)", "Дублювати (3)", "Копіювати|Ctrl+C", paste, "-", reset, "-", hide, "Видалити (3)|Delete"]),
    ];
    let mut h = of_every_kind();
    for (what, keys, want) in &kinds {
        open_on(&mut h, keys);
        assert_eq!(told(&h), *want, "{what}");
        close(&mut h);
    }
    // The pasted ones merged, or gone: there is something to paste.
    h.app.undo();
    assert!(h.doc().pending.is_empty());
    open_on(&mut h, &[a(0)]);
    assert!(told(&h).contains(&"Вставити|Ctrl+V".to_string()));
    close(&mut h);
    // A combined lane: separated, not combined, unless a channel more is selected with it; renamed by its first channel.
    h.app.active_doc_mut().unwrap().selection = [a(0), x(0)].into();
    assert!(h.app.active_doc_mut().unwrap().combine_selected());
    for (keys, split, renamed) in [(vec![a(0)], true, true), (vec![a(0), x(0)], true, true), (vec![a(0), a(1)], false, false), (vec![a(0), d(0)], true, false)] {
        open_on(&mut h, &keys);
        let t = told(&h);
        let has = |l: &str| t.iter().any(|r| r == l);
        assert_eq!((has("Роз’єднати канали"), has("Сумістити канали"), has(rename)), (split, !split, renamed), "{keys:?}: {t:?}");
        close(&mut h);
    }
    // A height or limits of its own can be given up.
    h.app.active_doc_mut().unwrap().chans[0].height = Some(1.2);
    open_on(&mut h, &[x(0)]);
    assert!(told(&h).contains(&"Повернути до початкового стану".to_string()), "the lane's height");
    close(&mut h);
    // Every channel selected cannot be deleted.
    let all: Vec<ChanKey> = crate::chandlg::rows(h.doc());
    open_on(&mut h, &all);
    assert!(told(&h).last().unwrap().starts_with("(Видалити ("));
    close(&mut h);
    // Nothing selected.
    h.app.active_doc_mut().unwrap().selection.clear();
    assert_eq!(h.app.lane_menu_rows(0, LaneMenuKind::Channels).len(), 1, "«Вставити» alone");
}

/// Each of the things below runs its command by a click and closes the menu; so do the two colours.
#[test]
fn the_actions_of_the_channel_menu_run_and_close_it() {
    let _g = crate::i18n::isolate();
    assert!(crate::i18n::set_language("uk"));
    let mut h = of_every_kind();
    h.app.undo();
    let (a, b) = (ChanKey::Analog(0), ChanKey::Analog(1));
    let (n, first) = (h.doc().osc.analog.len(), h.doc().osc.analog[0].id.clone());
    let pick = |h: &mut Harness, keys: &[ChanKey], label: &str| {
        open_on(h, keys);
        press(h, label);
        assert!(h.app.lane_menu.is_none(), "{label}: picked and closed");
    };
    for (label, target) in [("Назва", crate::app::ColorTarget::Name), ("Графік", crate::app::ColorTarget::Curve)] {
        pick(&mut h, &[a], label);
        assert_eq!((h.app.slots.color_target, h.app.slots.color_dialog.take().is_some()), (target, true), "{label}");
    }
    pick(&mut h, &[a, b], "Сумістити канали");
    assert_eq!(h.doc().group_of(a), h.doc().group_of(b));
    pick(&mut h, &[a], "Роз’єднати канали");
    assert!(h.doc().group_of(a).is_none() && h.doc().group_of(b).is_none());
    pick(&mut h, &[a], "Дублювати");
    assert!(h.doc().osc.analog.len() == n + 1 && h.doc().osc.analog[1].id == format!("{first} (2)"));
    h.app.undo();
    pick(&mut h, &[b], "Копіювати");
    pick(&mut h, &[a], "Вставити");
    assert_eq!(h.doc().pending.len(), 1);
    h.app.undo();
    let d = h.app.active_doc_mut().unwrap();
    d.chans[0].height = Some(1.2);
    d.set_shown_window(a, 1.0, 2.0);
    let steps = d.undo.len();
    pick(&mut h, &[a], "Повернути до початкового стану");
    assert_eq!((h.doc().shown_window(a), h.doc().chans[0].height, h.doc().undo.len()), (None, None, steps + 1), "the height and the limits, one step");
    pick(&mut h, &[a], "Приховати");
    assert!(!h.doc().chans[0].visible);
    h.app.undo();
    pick(&mut h, &[a, b], "Видалити (2)");
    assert!(h.app.dlg.delete.is_some(), "the question about the ones computed from them");
    h.app.answer_delete(Some(false));
    assert_eq!(h.doc().osc.analog.len(), n - 2);
}

/// «Дублювати» is off when the record can have no more copies; a click on it picks nothing.
#[test]
fn the_duplicate_row_is_off_without_room_for_a_copy() {
    let _g = crate::i18n::isolate();
    let mut h = Harness::new();
    // As many copies as channels, for a record past the limit.
    crate::setfile::MOST_VALUES.with(|m| m.set(0));
    let n = h.doc().osc.analog.len();
    let all: Vec<ChanKey> = crate::chandlg::rows(h.doc());
    h.app.duplicate_channels(0, &all);
    open_on(&mut h, &[ChanKey::Analog(0)]);
    press(&mut h, &count_label("cmenu-duplicate", 1));
    assert!(h.app.lane_menu.is_some() && h.doc().osc.analog.len() == 2 * n, "off, and the menu stays");
}

/// «Перейменувати…» opens the field on the channel's name, for a combined lane on its first channel's; a name that is not in
/// view is brought there.
#[test]
fn the_menus_rename_opens_the_field_on_the_name() {
    let _g = crate::i18n::isolate();
    let rename = |h: &mut Harness, key: egui::Key| {
        h.frame(vec![egui::Event::Text("Qz7".into())]);
        h.frame(vec![event::key(key)]);
        h.frame(vec![egui::Event::Key { key, physical_key: None, pressed: false, repeat: false, modifiers: Default::default() }]);
        h.idle(2);
        assert!(h.app.drags.rename_edit.is_none());
    };
    let name = |h: &Harness, k: ChanKey| crate::chandlg::row_name(h.doc(), k);
    for k in [ChanKey::Analog(1), ChanKey::Computed(0), PASTED, PASTED_DISCRETE, ChanKey::Digital(1)] {
        let mut h = of_every_kind();
        open_on(&mut h, &[k]);
        press(&mut h, &tr("cmenu-rename"));
        assert!(h.app.lane_menu.is_none());
        assert_eq!(h.app.drags.rename_edit.as_ref().map(|e| e.0), Some(k));
        rename(&mut h, egui::Key::Enter);
        assert_eq!(name(&h, k), "Qz7", "{k:?}");
    }
    // By the keys: the Enter that picked it is let go in the field, and does not end it.
    let mut h = of_every_kind();
    let d = h.app.active_doc_mut().unwrap();
    d.selection = [ChanKey::Analog(0), ChanKey::Computed(0)].into();
    assert!(d.combine_selected());
    open_on(&mut h, &[ChanKey::Analog(0), ChanKey::Computed(0)]);
    for k in [egui::Key::ArrowDown; 4] {
        key(&mut h, k);
    }
    h.frame(vec![event::key(egui::Key::Enter)]);
    h.frame(vec![]);
    h.frame(vec![egui::Event::Key { key: egui::Key::Enter, physical_key: None, pressed: false, repeat: false, modifiers: Default::default() }]);
    h.idle(2);
    assert_eq!(h.app.drags.rename_edit.as_ref().map(|e| e.0), Some(ChanKey::Analog(0)));
    rename(&mut h, egui::Key::Enter);
    assert_eq!(name(&h, ChanKey::Analog(0)), "Qz7");
    // The lane's name above the view, and below it.
    for above in [true, false] {
        let mut h = Harness::new();
        h.app.active_doc_mut().unwrap().chans.iter_mut().for_each(|c| c.height = Some(4.0));
        h.idle(2);
        let h0 = lane_layout(h.doc())[0].h;
        h.app.active_doc_mut().unwrap().vscroll = if above { -h0 / 2.0 } else { 0.0 };
        h.idle(2);
        let k = ChanKey::Analog(if above { 0 } else { (0..).find(|&i| border_y(&h, i) > h.plot_bottom()).unwrap() + 1 });
        h.app.run_menu_cmd(0, MenuCmd::Rename(k));
        h.idle(4);
        assert_eq!(h.app.drags.rename_edit.as_ref().map(|e| e.0), Some(k), "above {above}");
        assert!(!h.doc().set.modified);
        rename(&mut h, egui::Key::Enter);
        assert_eq!(name(&h, k), "Qz7");
    }
}

/// #426: with several diagrams of one type its button has a list of them, each with its tick, which leaves the menu open:
/// №1 is the record's own flag, a copy has a choice of its own and leaves the record unmodified. «На всіх», when it is on all
/// of them «На жодній».
#[test]
fn several_diagrams_of_a_type_are_listed() {
    for lang in ["uk", "en"] {
        let _g = crate::i18n::isolate();
        assert!(crate::i18n::set_language(lang));
        let mut h = Harness::new();
        let (v2, v3) = (h.app.add_copy(Pane::Vector), h.app.add_copy(Pane::Vector));
        open_channel_menu(&mut h);
        let (i, serial) = (selected(&h), h.doc().serial);
        let id = h.doc().osc.analog[i].id.clone();
        h.app.active_doc_mut().unwrap().chans[i].on_vector = false;
        h.app.active_doc_mut().unwrap().set.modified = false;
        let on = |h: &Harness| [h.doc().chans[i].on_vector, h.app.insts[v2].chans.get(&serial).is_some_and(|c| c.on.get(&id) == Some(&true)), h.app.insts[v3].chans.get(&serial).is_some_and(|c| c.on.get(&id) == Some(&true))];
        let state = |h: &Harness| rows(h).iter().find_map(|r| if let PanelRow::Buttons { cells, .. } = r { cells.iter().find(|c| c.label == tr("cmenu-btn-vector")).map(|c| c.state) } else { None }).unwrap();
        let [one, two, three] = [PaneId::VECTOR, v2, v3].map(crate::views::pane_name);
        assert!(text_at(&h, &one).is_none(), "{lang}: the list is closed");
        // The other types have one diagram: no list.
        press(&mut h, &tr("cmenu-btn-freq"));
        press(&mut h, &tr("cmenu-btn-vector"));
        let y = |h: &Harness| [&one, &two, &three].map(|n| text_at(h, n).unwrap_or_else(|| panic!("{lang}: {n}")).y);
        let at = y(&h);
        assert!(at[0] < at[1] && at[1] < at[2], "{lang}: in order");
        assert_eq!((marks(&h).len(), state(&h), on(&h)), (0, State::None, [false; 3]));
        press(&mut h, &two);
        assert_eq!((state(&h), on(&h), h.doc().set.modified), (State::Some, [false, true, false], false), "{lang}: the copy alone");
        let ticks = marks(&h);
        assert!(ticks.len() == 1 && (ticks[0].y - at[1]).abs() < 12.0, "{lang}: its tick");
        press(&mut h, &tr("cmenu-on-all"));
        assert_eq!((state(&h), on(&h), marks(&h).len()), (State::All, [true; 3], 3), "{lang}");
        press(&mut h, &one);
        assert_eq!((state(&h), on(&h)), (State::Some, [false, true, true]), "{lang}: the record's own");
        press(&mut h, &one);
        press(&mut h, &tr("cmenu-on-none"));
        assert_eq!((state(&h), on(&h), marks(&h).len()), (State::None, [false; 3], 0), "{lang}");
        press(&mut h, &tr("cmenu-btn-vector"));
        assert!(h.app.lane_menu.is_some() && text_at(&h, &one).is_none(), "{lang}: the button closes its list again");
    }
}

/// The list follows a renumbering: №1 closed, «… діаграма» is the former №2, with the record's flag, and «… 2» the former №3.
#[test]
fn the_list_of_diagrams_follows_a_renumber() {
    let _g = crate::i18n::isolate();
    let mut h = Harness::new();
    let (v2, v3) = (h.app.add_copy(Pane::Vector), h.app.add_copy(Pane::Vector));
    let li = open_channel_menu(&mut h);
    close(&mut h);
    let (i, serial, ai) = (selected(&h), h.doc().serial, h.app.active.unwrap());
    let (name, u3) = (h.doc().osc.analog[i].id.clone(), h.app.insts[v3].uid);
    h.app.docs[ai].chans[i].on_vector = false;
    h.app.toggle_copy_flag(ai, v2);
    h.app.remove_diagram(PaneId::VECTOR);
    assert!(h.doc().chans[i].on_vector && h.doc().set.modified, "№2's choice is the record's now");
    h.button(h.row(li), egui::PointerButton::Secondary);
    press(&mut h, &tr("cmenu-btn-vector"));
    assert!(text_at(&h, &crate::views::pane_name(v3)).is_none(), "two rows, no «… 3»");
    let first = text_at(&h, &crate::views::pane_name(PaneId::VECTOR)).unwrap();
    let ticks = marks(&h);
    assert!(ticks.len() == 1 && (ticks[0].y - first.y).abs() < 12.0, "№1's");
    press(&mut h, &crate::views::pane_name(v2));
    assert!(h.app.insts[v2].uid == u3 && h.app.insts[v2].chans[&serial].on[&name] && h.doc().chans[i].on_vector);
}

/// The keys: ↑ ↓ between the rows, ← → along the buttons, Space or Enter presses one and leaves the menu open, → on «›» goes
/// into its list, ← and Esc come back; the arrows move no visor meanwhile.
#[test]
fn the_channel_menu_follows_the_keyboard() {
    use egui::Key::{ArrowDown, ArrowLeft, ArrowRight, Enter, Escape, Space};
    let _g = crate::i18n::isolate();
    let mut h = Harness::new();
    let copy = h.app.add_copy(Pane::Vector);
    open_channel_menu(&mut h);
    let (i, serial, v1) = (selected(&h), h.doc().serial, h.doc().main_cursor);
    let name = h.doc().osc.analog[i].id.clone();
    let hot = |h: &Harness| keys(h).hot;
    for k in [ArrowDown, ArrowRight, Space] {
        key(&mut h, k);
    }
    assert_eq!((hot(&h), h.doc().chans[i].mode), (Some(egui::Id::new("cmenu-btn-rms")), ValueMode::Rms));
    for k in [ArrowRight, ArrowRight, Enter] {
        key(&mut h, k);
    }
    assert!(h.doc().chans[i].remove_dc && h.app.lane_menu.is_some());
    // The row of the diagrams, whose second has a list.
    key(&mut h, ArrowDown);
    while hot(&h) != Some(egui::Id::new("cmenu-btn-vector")) {
        key(&mut h, ArrowLeft);
    }
    key(&mut h, ArrowRight);
    assert_eq!((keys(&h).in_sub, keys(&h).sub_hot), (true, Some(egui::Id::new(PaneId::VECTOR))), "→: in, the first row hot");
    key(&mut h, ArrowDown);
    key(&mut h, Space);
    assert!(h.app.insts[copy].chans[&serial].on[&name] && keys(&h).in_sub, "ticked, and the list stays");
    key(&mut h, ArrowLeft);
    assert!(!keys(&h).in_sub && text_at(&h, &crate::views::pane_name(copy)).is_none(), "←: out, closed");
    key(&mut h, Enter);
    assert!(keys(&h).in_sub);
    key(&mut h, Escape);
    assert!(!keys(&h).in_sub && h.app.lane_menu.is_some(), "Esc: out of the list, the menu stays");
    key(&mut h, Escape);
    assert!(h.app.lane_menu.is_none() && h.doc().main_cursor == v1);
}

/// A formula that fails in the calculation a button ends in puts up its box: the menu goes, for the box has the keys.
#[test]
fn a_box_put_up_by_a_button_closes_the_menu() {
    let _g = crate::i18n::isolate();
    let mut h = Harness::new();
    h.app.active_doc_mut().unwrap().loose_defs = vec![("Bad".into(), "NoSuch*2".into())];
    open_on(&mut h, &[ChanKey::Analog(0)]);
    press(&mut h, &tr("cmenu-btn-rms"));
    assert!(h.app.dlg.alert().is_some() && h.app.lane_menu.is_none());
}

// ---- the buttons against a plain model

/// What the buttons are of, one channel: `None` where it is nothing to it.
#[derive(Debug, Clone, PartialEq)]
struct Plain {
    k: ChanKey,
    mode: Option<ValueMode>,
    dc: Option<bool>,
    invert: bool,
    adc: Option<bool>,
    /// On each diagram: the frequency one and its copy, the vector one and its two, the circle one.
    on: Option<Vec<bool>>,
    format: [bool; 3],
    /// Its unit, none in ADC counts.
    unit: String,
    lane: Option<u32>,
}

fn plain(h: &Harness, panes: &[PaneId]) -> Vec<Plain> {
    let d = h.doc();
    let copy = |p: PaneId, n: &str| h.app.insts[p].chans.get(&d.serial).is_some_and(|c| c.on.get(n) == Some(&true));
    let on = |n: &str, own: [bool; 3]| Some(panes.iter().map(|&p| if p.n > 0 { copy(p, n) } else { own[[Pane::Frequency, Pane::Vector, Pane::Circle].iter().position(|&k| k == p.kind).unwrap()] }).collect());
    let format = |k: ChanKey| { let s = d.name_style_of(k); [s.bold, s.italic, s.underline] };
    crate::chandlg::rows(d)
        .into_iter()
        .map(|k| {
            let none = Plain { k, mode: None, dc: None, invert: false, adc: None, on: None, format: format(k), unit: String::new(), lane: d.group_of(k) };
            match k {
                ChanKey::Analog(i) => {
                    let c = &d.chans[i];
                    Plain { mode: Some(c.mode), dc: Some(c.remove_dc), invert: c.invert, adc: Some(c.adc_counts), on: on(&d.osc.analog[i].id, [c.on_freq, c.on_vector, c.on_circle]), unit: if c.adc_counts { String::new() } else { d.osc.analog[i].unit.clone() }, ..none }
                }
                ChanKey::Computed(j) if d.pending_digital(j) => Plain { invert: d.computed[j].invert, ..none },
                ChanKey::Computed(j) => {
                    let c = &d.computed[j];
                    Plain { mode: Some(c.mode), dc: Some(c.remove_dc), invert: c.invert, adc: (k == PASTED).then_some(c.adc_counts), on: on(&c.name, [c.on_freq, c.on_vector, c.on_circle]), unit: if c.adc_counts { String::new() } else { c.unit.clone() }, ..none }
                }
                ChanKey::Digital(i) => Plain { invert: d.dig(i).invert, ..none },
                ChanKey::Axis(_) => unreachable!(),
            }
        })
        .collect()
}

/// The buttons of the model: the key, and what it is of a channel.
type Of = Box<dyn Fn(&Plain) -> Option<bool>>;

fn buttons() -> Vec<(&'static str, Of)> {
    let mode = |m: ValueMode| -> Of { Box::new(move |p| p.mode.map(|n| n == m)) };
    let format = |n: usize| -> Of { Box::new(move |p| Some(p.format[n])) };
    vec![
        ("cmenu-btn-instant", mode(ValueMode::Instant)),
        ("cmenu-btn-rms", mode(ValueMode::Rms)),
        ("cmenu-btn-dft", mode(ValueMode::FirstHarmonic)),
        ("cmenu-btn-dc", Box::new(|p| p.dc)),
        ("cmenu-btn-invert", Box::new(|p| Some(p.invert))),
        ("cmenu-btn-adc", Box::new(|p| p.adc)),
        ("cmenu-btn-bold", format(0)),
        ("cmenu-btn-italic", format(1)),
        ("cmenu-btn-underline", format(2)),
    ]
}

/// All, some or none of the channels that it is something to; `None`: of none, the button is not there.
fn stands(of: &[Plain], has: &dyn Fn(&Plain) -> Option<bool>) -> Option<State> {
    let v: Vec<bool> = of.iter().filter_map(has).collect();
    let n = v.iter().filter(|b| **b).count();
    (!v.is_empty()).then_some(if n == 0 { State::None } else if n == v.len() { State::All } else { State::Some })
}

/// Random states and selections of every kind: each button shows none, some or all as the plain model has it, and a press on it
/// by the pointer, or on a tick of a list, gives it to all the selected channels, or takes it from them when they all have it;
/// nothing else changes, and the menu stays open.
#[test]
fn the_buttons_are_as_a_plain_model_has_them() {
    let _g = crate::i18n::isolate();
    let (seeds, presses) = (std::env::var("FV_MENU_SEEDS").ok().and_then(|v| v.parse().ok()).unwrap_or(12u64), 14);
    for seed in 0..seeds {
        let mut x = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
        let mut random = move |n: usize| {
            x = x.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            (x >> 33) as usize % n
        };
        let mut h = of_every_kind();
        let panes = [PaneId::FREQUENCY, h.app.add_copy(Pane::Frequency), PaneId::VECTOR, h.app.add_copy(Pane::Vector), h.app.add_copy(Pane::Vector), PaneId::CIRCLE];
        let mut log = Vec::new();
        for _ in 0..3 {
            let all: Vec<ChanKey> = crate::chandlg::rows(h.doc());
            // A sort of channel, or any.
            let sort = random(3);
            let curve = |k: &ChanKey| matches!(k, ChanKey::Analog(_)) || matches!(k, ChanKey::Computed(j) if *j < 3);
            let of: Vec<ChanKey> = all.iter().copied().filter(|k| sort == 2 || curve(k) == (sort == 0)).collect();
            {
                let d = h.app.active_doc_mut().unwrap();
                // (Two of them may be on the circle diagram.)
                for (j, u) in [(0, "Ohm"), (1, ["Ohm", "V", ""][random(3)])] {
                    d.computed[j].unit = u.into();
                }
                for &k in &all {
                    let bits = random(1024);
                    let b = |n: usize| bits >> n & 1 == 1;
                    NamePart::ALL.into_iter().enumerate().for_each(|(n, p)| { d.set_name_part(k, p, b(n)); });
                    let mode = [ValueMode::Instant, ValueMode::Rms, ValueMode::FirstHarmonic][random(3)];
                    match k {
                        ChanKey::Analog(i) => {
                            let c = &mut d.chans[i];
                            (c.mode, c.remove_dc, c.invert, c.adc_counts, c.on_freq, c.on_vector) = (mode, b(3), b(4), b(5) && b(6), b(7), b(8));
                        }
                        ChanKey::Computed(j) => {
                            let c = &mut d.computed[j];
                            (c.mode, c.remove_dc, c.invert, c.on_freq) = (mode, b(3), b(4), b(7));
                            d.reflag_computed(j);
                        }
                        // (Its DC bit and its mode are nothing to it, and are to show nowhere.)
                        ChanKey::Digital(i) => { let f = d.dig_mut(i); (f.invert, f.remove_dc, f.mode) = (b(4), b(3), mode) }
                        ChanKey::Axis(_) => {}
                    }
                }
                d.recompute_signals();
            }
            let picked: Vec<ChanKey> = { let n = 1 + random(4); (0..n).map(|_| of[random(of.len())]).collect() };
            log.push(format!("{picked:?}"));
            open_on(&mut h, &picked);
            for _ in 0..presses {
                let model = plain(&h, &panes);
                let sel: Vec<Plain> = model.iter().filter(|p| h.doc().selection.contains(&p.k)).cloned().collect();
                let tag = format!("seed {seed}: {log:#?}\n{sel:#?}");
                // What is drawn from.
                let shown: Vec<(egui::Id, State, bool)> = rows(&h).into_iter().filter_map(|r| if let PanelRow::Buttons { cells, .. } = r { Some(cells) } else { None }).flatten().map(|c| (c.key, c.state, c.on)).collect();
                let find = |key: &str| shown.iter().find(|s| s.0 == egui::Id::new(key)).map(|s| (s.1, s.2));
                let buttons = buttons();
                for (key, of) in &buttons {
                    assert_eq!(find(key), stands(&sel, of).map(|s| (s, true)), "{key}, {tag}");
                }
                let units = |ok: &dyn Fn(&str) -> bool| sel.iter().filter(|p| p.on.is_some()).all(|p| ok(&p.unit) || matches!(p.k, ChanKey::Computed(_)) && p.unit.is_empty());
                let may = [true, units(&crate::diagram::vector_unit_ok), units(&crate::diagram::circle_flag_unit_ok)];
                let ranges = [0..2, 2..5, 5..6];
                for ((key, range), may) in ["cmenu-btn-freq", "cmenu-btn-vector", "cmenu-btn-circle"].into_iter().zip(&ranges).zip(may) {
                    // All the channels on all the diagrams of the type.
                    let each: Vec<Option<State>> = range.clone().map(|n| stands(&sel, &|p| p.on.as_ref().map(|on| on[n]))).collect();
                    let want = each[0].map(|_| if each.iter().all(|s| *s == Some(State::All)) { State::All } else if each.iter().all(|s| *s == Some(State::None)) { State::None } else { State::Some });
                    assert_eq!(find(key), want.map(|s| (s, may)), "{key}, {tag}");
                }
                // A press.
                let mut want = model.clone();
                let chosen = |p: &Plain| sel.iter().any(|s| s.k == p.k);
                let n = random(buttons.len() + panes.len());
                if let Some((key, of)) = buttons.get(n) {
                    let Some(s) = stands(&sel, of) else { continue };
                    log.push(key.to_string());
                    let on = s != State::All;
                    for p in &mut want {
                        // (A combined lane takes the mode as a whole.)
                        let here = chosen(p) || n < 3 && p.lane.is_some() && sel.iter().any(|s| s.lane == p.lane);
                        if !here || of(p).is_none() {
                            continue;
                        }
                        match n {
                            0..=2 => p.mode = Some([ValueMode::Instant, ValueMode::Rms, ValueMode::FirstHarmonic][n]),
                            3 => p.dc = Some(on),
                            4 => p.invert = on,
                            5 => p.adc = Some(on),
                            _ => p.format[n - 6] = on,
                        }
                    }
                    press(&mut h, &tr(key));
                } else {
                    let (n, all) = (n - buttons.len(), random(4) == 0);
                    let t = ranges.iter().position(|r| r.contains(&n)).unwrap();
                    let key = ["cmenu-btn-freq", "cmenu-btn-vector", "cmenu-btn-circle"][t];
                    if find(key).is_none_or(|f| !f.1) {
                        continue;
                    }
                    let state = |n: usize| stands(&sel, &|p| p.on.as_ref().map(|on| on[n])) == Some(State::All);
                    let whole = all && t < 2;
                    let on = if whole { !ranges[t].clone().all(state) } else { !state(n) };
                    for p in want.iter_mut().filter(|p| chosen(p)) {
                        for m in if whole { ranges[t].clone() } else { n..n + 1 } {
                            p.on.iter_mut().for_each(|v| v[m] = on);
                        }
                    }
                    log.push(format!("{} {}", panes[n].n, if whole { "on all" } else { key }));
                    if t < 2 && text_at(&h, &crate::views::pane_name(panes[n])).is_none() {
                        press(&mut h, &tr(key));
                    }
                    match (t, whole) {
                        (2, _) => press(&mut h, &tr(key)),
                        (_, true) => press(&mut h, &tr(if on { "cmenu-on-all" } else { "cmenu-on-none" })),
                        _ => press(&mut h, &crate::views::pane_name(panes[n])),
                    }
                }
                let mut now = plain(&h, &panes);
                // (The units go and come with the ADC counts; what is on a diagram that has no such unit leaves it.)
                for (a, b) in now.iter_mut().zip(&mut want) {
                    b.unit.clone_from(&a.unit);
                    if let (Some(x), Some(y)) = (&mut a.on, &mut b.on) {
                        if !crate::diagram::circle_pane_unit_ok(&a.unit) { (x[5], y[5]) = (false, false) }
                        if !crate::diagram::vector_unit_ok(&a.unit) { x[2..5].iter_mut().chain(&mut y[2..5]).for_each(|v| *v = false) }
                    }
                }
                assert!(now == want, "{tag}\n{:#?}", now.iter().zip(&want).filter(|(a, b)| a != b).collect::<Vec<_>>());
                assert!(h.app.lane_menu.is_some() && h.app.dlg.alert().is_none(), "{tag}");
            }
            close(&mut h);
        }
    }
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

/// Review of #426, Minor 3: the submenu is forgotten when its menu closes by a press outside: a press where it was closes
/// the next menu.
#[test]
fn a_closed_menus_submenu_is_forgotten() {
    let _g = crate::i18n::isolate();
    let mut h = Harness::new();
    h.app.add_copy(crate::app::Pane::Vector);
    let li = open_channel_menu(&mut h);
    // The pointer rests far away; the keys open the list (no pointer move closes it).
    let far = Pos2::new(SCREEN.x - 20.0, SCREEN.y / 2.0);
    h.frame(vec![egui::Event::PointerMoved(far)]);
    for k in [egui::Key::ArrowDown, egui::Key::ArrowDown, egui::Key::ArrowRight, egui::Key::ArrowRight] {
        key(&mut h, k);
    }
    let area = crate::widgets::panel::sub_area(lane_menu_id(h.app.lane_menu.unwrap().serial));
    let sub = h.ctx.memory(|m| m.area_rect(area)).expect("the open list");
    // A press outside both closes them.
    let ev = |pressed| event::primary(far, pressed);
    h.frame(vec![ev(true)]);
    h.frame(vec![ev(false)]);
    h.frame(vec![]);
    assert!(h.app.lane_menu.is_none());
    h.button(h.row(li), egui::PointerButton::Secondary);
    assert!(h.app.lane_menu.is_some() && !h.menu_rect().contains(sub.center()));
    h.button(sub.center(), egui::PointerButton::Primary);
    assert!(h.app.lane_menu.is_none(), "a press where the old list was is outside the new menu");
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
        assert!(h.doc().comments.is_empty(), "tool {mode}");
    }
    // An area drawn from the next lane over the axis stays on the channels.
    h.app.active_doc_mut().unwrap().comment_mode = 3;
    let from = Pos2::new(700.0, border_y(&h, 2) - 30.0);
    h.frame(vec![egui::Event::PointerMoved(from), event::primary(from, true)]);
    h.frame(vec![egui::Event::PointerMoved(Pos2::new(800.0, y))]);
    h.frame(vec![event::primary(Pos2::new(800.0, y), false)]);
    h.idle(1);
    let areas: Vec<_> = h.doc().comments.iter().filter_map(|c| if let crate::comments::CommentKind::Area { chan_from, chan_to, .. } = c.kind { Some((chan_from, chan_to)) } else { None }).collect();
    assert_eq!(areas, [(ChanKey::Analog(1), ChanKey::Analog(1))]);
    h.app.active_doc_mut().unwrap().comment_mode = 0;
    h.held = egui::Modifiers::SHIFT;
    h.button(Pos2::new(900.0, y), egui::PointerButton::Primary);
    assert!(h.doc().hviz.iter().all(|v| !v.shown && v.chan.is_none()));
}
