//! The application menu, its key tips, the shortcuts, the context menus and copying.

use super::*;

/// Keytips: F10 shows them, «F» opens the application menu and
/// descends into it, Esc closes it and backs out, Esc again leaves.
#[test]
fn keytips_open_the_application_menu() {
    let mut app = demo(&[]);
    let ctx = egui::Context::default();
    let size = Vec2::new(1320.0, 860.0);
    let key = |key| vec![event::key(key)];
    let menu_open = |app: &App, ctx: &egui::Context| {
        let (bar, ..) = app.chrome.kt_bar.expect("the application button was drawn");
        let state = egui::menu::BarState::load(ctx, bar);
        let root: &Option<egui::menu::MenuRoot> = &state;
        root.is_some()
    };
    frames(&mut app, &ctx, size, vec![vec![], key(egui::Key::F10), vec![]]);
    assert_eq!(app.chrome.keytips.level, Some(keytips::Level::Tabs));
    assert!(app.geo.kt_rects.iter().any(|(t, r, _)| *t == keytips::Target::AppButton && r.width() > 0.0));
    frames(&mut app, &ctx, size, vec![key(egui::Key::F), vec![], vec![]]);
    assert_eq!(app.chrome.keytips.level, Some(keytips::Level::AppMenu));
    assert!(menu_open(&app, &ctx), "«F» opens the application menu");
    assert!(app.geo.kt_rects.iter().any(|(t, ..)| *t == keytips::Target::PrintMain), "its rows carry keytips: {:?}", app.geo.kt_rects);
    frames(&mut app, &ctx, size, vec![key(egui::Key::Escape), vec![]]);
    assert_eq!(app.chrome.keytips.level, Some(keytips::Level::Tabs));
    assert!(!menu_open(&app, &ctx), "Esc closes it");
    frames(&mut app, &ctx, size, vec![key(egui::Key::Escape), vec![]]);
    assert!(!app.chrome.keytips.shown());
}

/// #318: the «?» button is gone; the key tip «A» it had no longer exists, and pressing «A» after F10 opens nothing.
#[test]
fn there_is_no_help_button_or_key_tip() {
    let mut app = demo(&[]);
    let ctx = egui::Context::default();
    let size = Vec2::new(1320.0, 860.0);
    let key = |key| vec![event::key(key)];
    assert!(!keytips::tips(keytips::Level::Tabs).iter().any(|(k, _)| k == "A"), "no «A» key tip");
    frames(&mut app, &ctx, size, vec![vec![], key(egui::Key::F10), vec![]]);
    frames(&mut app, &ctx, size, vec![key(egui::Key::A), vec![], vec![]]);
    assert!(!app.slots.show_about);
}

/// F10 → «F» → an item's Latin letter runs that item, as a click on its row does, and closes the menu: Open (the
/// system dialog), Settings, File parameters, Close (the demo record goes).
#[test]
fn a_file_menu_letter_runs_its_item() {
    let (_gate, _answer) = sysdlg::testing::gate();
    let key = |key| vec![event::key(key)];
    let size = Vec2::new(1320.0, 860.0);
    for (letter, name) in [(egui::Key::O, "Open"), (egui::Key::T, "Settings"), (egui::Key::R, "File parameters"), (egui::Key::Q, "Close")] {
        let mut app = demo(&[]);
        let ctx = egui::Context::default();
        frames(&mut app, &ctx, size, vec![vec![], key(egui::Key::F10), vec![]]);
        frames(&mut app, &ctx, size, vec![key(egui::Key::F), vec![], vec![]]);
        assert_eq!(app.chrome.keytips.level, Some(keytips::Level::AppMenu), "{name}: the menu level");
        let docs = app.docs.len();
        frames(&mut app, &ctx, size, vec![key(letter), vec![]]);
        let ran = match name {
            "Open" => app.slots.sysdlg.is_some(),
            "Settings" => app.slots.show_settings,
            "File parameters" => app.slots.show_file_params,
            _ => app.docs.len() + 1 == docs,
        };
        assert!(ran, "{name}: its letter ran the command");
        let (bar, ..) = app.chrome.kt_bar.expect("the application button was drawn");
        let state = egui::menu::BarState::load(&ctx, bar);
        let root: &Option<egui::menu::MenuRoot> = &state;
        assert!(root.is_none(), "{name}: the menu closed");
        assert!(!app.chrome.keytips.shown(), "{name}: the keytips are gone");
    }
}

/// #318: «Про програму…» is the last row of «Файл» → «Додатково» and opens the About box.
#[test]
fn about_is_in_the_application_menus_extras_page() {
    use ribbon::{app_sub_id, AppSub};
    let mut w = Win::new();
    w.press(egui::PointerButton::Primary, Pos2::new(62.0, 116.0), Pos2::new(62.0, 116.0));
    let menu = w.ctx.memory(|m| {
        let ids = m.areas().visible_layer_ids();
        ids.iter().filter(|l| l.order == egui::Order::Foreground).filter_map(|l| m.area_rect(l.id)).max_by(|a, b| a.area().total_cmp(&b.area()))
    });
    let menu = menu.expect("the menu is open");
    let sub = |w: &Win| w.ctx.data(|d| d.get_temp::<(Option<AppSub>, u64)>(app_sub_id())).and_then(|s| s.0);
    (0..(menu.height() as i32 / 4))
        .map(|k| Pos2::new(menu.left() + 40.0, menu.top() + 4.0 * k as f32))
        .find(|&p| {
            w.run(vec![egui::Event::PointerMoved(p)]);
            w.idle(1);
            sub(&w) == Some(AppSub::Extras)
        })
        .expect("a «Додатково» item");
    // The rows' texts, in the order drawn.
    let raw = next_input(&w.ctx, Vec2::new(1320.0, 860.0), vec![]);
    let out = w.ctx.run(raw, |ctx| w.app.frame_ui(ctx));
    let rows: Vec<(Pos2, String)> = out
        .shapes
        .iter()
        .filter_map(|s| match &s.shape {
            egui::Shape::Text(t) => Some((t.pos, t.galley.text().to_string())),
            _ => None,
        })
        .collect();
    let about = rows.iter().find(|(_, t)| t == "Про програму…").expect("«Про програму…» in the page").0;
    let last_extra = rows.iter().find(|(_, t)| t.starts_with("Експорт зображення вікна")).expect("the page's rows").0;
    assert!(about.y > last_extra.y, "last on the page");
    let at = about + Vec2::new(20.0, 6.0);
    w.run(vec![egui::Event::PointerMoved(Pos2::new(menu.left() + 230.0, at.y)), egui::Event::PointerMoved(at)]);
    w.press(egui::PointerButton::Primary, at, at);
    assert!(w.app.slots.show_about, "the About box opened");
}

/// The File button (the first of the ribbon, 82 × 95) opens the application menu from any point of it.
#[test]
fn the_file_button_opens_the_menu_from_any_point() {
    let top = ribbon::caption_h() + 1.0;
    for at in [Pos2::new(30.0, top + 25.0), Pos2::new(62.0, top + 66.0), Pos2::new(95.0, top + 105.0)] {
        let mut w = Win::new();
        let open = |w: &Win| w.ctx.memory(|m| m.areas().visible_layer_ids().iter().any(|l| l.order == egui::Order::Foreground && m.area_rect(l.id).is_some_and(|r| r.width() > 400.0)));
        assert!(!open(&w));
        w.press(egui::PointerButton::Primary, at, at);
        assert!(open(&w), "the menu opened from {at:?}");
    }
}

/// «Зберегти» and «Зберегти як…» say what each writes in a tooltip; the other items have none (#574).
#[test]
fn the_two_saves_have_tooltips_in_the_menu() {
    let mut w = Win::new();
    w.press(egui::PointerButton::Primary, Pos2::new(62.0, 116.0), Pos2::new(62.0, 116.0));
    let tip_over = |w: &mut Win, y: f32| {
        w.run(vec![egui::Event::PointerMoved(Pos2::new(120.0, y))]);
        w.idle(16);
        crate::tips::visible_anchor(&w.ctx).is_some_and(|r| r.y_range().contains(y))
    };
    // The rows from the menu's top: Open, Save, Save as, Explorer.
    assert_eq!([176.0, 220.0, 264.0, 312.0].map(|y| tip_over(&mut w, y)), [false, true, true, false]);
}

/// The «Файл» menu is the application menu's panel, 552 px wide, not the
/// window's width; hovering «Друк» puts its sub-items in the right
/// column.
#[test]
fn app_menu_is_two_columns_and_shows_print_items_on_the_right() {
    use ribbon::{app_sub_id, AppSub};
    let mut w = Win::new();
    w.app.mru = vec!["/data/a.cfg".into()];
    w.press(egui::PointerButton::Primary, Pos2::new(62.0, 116.0), Pos2::new(62.0, 116.0));
    let menu = w.ctx.memory(|m| {
        let ids = m.areas().visible_layer_ids();
        ids.iter().filter(|l| l.order == egui::Order::Foreground).filter_map(|l| m.area_rect(l.id)).max_by(|a, b| a.area().total_cmp(&b.area()))
    });
    let menu = menu.expect("the menu is open");
    assert!((551.0..=556.0).contains(&menu.width()), "{menu:?}");
    let sub = |w: &Win| w.ctx.data(|d| d.get_temp::<(Option<AppSub>, u64)>(app_sub_id())).and_then(|s| s.0);
    assert_eq!(sub(&w), None);
    let print = (0..(menu.height() as i32 / 4))
        .map(|k| Pos2::new(menu.left() + 40.0, menu.top() + 4.0 * k as f32))
        .find(|&p| {
            w.run(vec![egui::Event::PointerMoved(p)]);
            w.idle(1);
            sub(&w) == Some(AppSub::Print)
        })
        .expect("a «Друк» item");
    // Across to the first sub-item, «Параметри сторінки» (under the 6 px top margin and the column's 30 px header).
    let target = Pos2::new(menu.left() + 340.0, menu.top() + 6.0 + 30.0 + 15.0);
    w.run(vec![egui::Event::PointerMoved(Pos2::new(menu.left() + 275.0, print.y))]);
    // Windows' page setup is a system dialog: held up by the test gate, so the frames cannot see it ended.
    #[cfg(windows)]
    let _gate = crate::sysdlg::testing::gate();
    w.press(egui::PointerButton::Primary, target, target);
    assert!(w.app.page_setup_is_up(), "page setup opened from the right column");
}

/// The File menu open in a window of 1280 × 800 pixels at 150 %, which is lower than the menu (#716).
fn low_window_with_the_file_menu() -> Win {
    let mut app = demo(&[]);
    app.mru = (0..10).map(|k| format!("/data/r{k}.cfg").into()).collect();
    let mut w = Win::over(app);
    w.size = Vec2::new(1280.0, 800.0);
    w.idle(3);
    let ctx = w.ctx.clone();
    w.app.kt_menu(&ctx, true);
    w.idle(3);
    w
}

fn file_menu(w: &Win) -> Rect {
    let of = |m: &egui::Memory| {
        let ids = m.areas().visible_layer_ids();
        ids.iter().filter(|l| l.order == egui::Order::Foreground).filter_map(|l| m.area_rect(l.id)).max_by(|a, b| a.area().total_cmp(&b.area()))
    };
    w.ctx.memory(of).expect("the menu is open")
}

/// Where `label` stands, when it is drawn whole inside its clip.
fn shown_at(w: &Win, label: &str) -> Option<Pos2> {
    w.shapes.iter().find_map(|c| if let egui::Shape::Text(t) = &c.shape { (t.galley.text() == label && c.clip_rect.contains_rect(Rect::from_min_size(t.pos, t.galley.size()))).then(|| t.pos + t.galley.size() / 2.0) } else { None })
}

/// #716: a File menu higher than the window is cut to it, and every row of both columns is in reach by the wheel, by the
/// arrows at its ends and by the keys.
#[test]
fn a_file_menu_higher_than_the_window_scrolls() {
    let _lang = i18n::isolate();
    dpi::with_dpi(144, || {
        let (first, last) = ("Відкрити…", "Додатково");
        let mut w = low_window_with_the_file_menu();
        let menu = file_menu(&w);
        assert!(menu.top() > 100.0 && menu.bottom() <= 800.0, "{menu:?}");
        assert!(shown_at(&w, first).is_some() && shown_at(&w, last).is_none(), "{:?}", shown_at(&w, last));
        // A row that is scrolled away has its keytip's letter, and no tip drawn somewhere else.
        let tips: Vec<(keytips::Target, Rect)> = w.app.geo.kt_rects.iter().map(|t| (t.0, t.1)).collect();
        assert!(tips.iter().all(|(t, r)| !r.is_positive() || *t == keytips::Target::AppButton || menu.contains_rect(*r)), "{tips:?}");
        assert!(tips.iter().any(|(t, r)| *t == keytips::Target::Extras && !r.is_positive()));
        // The wheel over the left column.
        let over = Pos2::new(menu.left() + 100.0, menu.center().y);
        w.run(vec![egui::Event::PointerMoved(over)]);
        for _ in 0..12 {
            w.run(vec![event::wheel(-1.0, egui::Modifiers::NONE)]);
        }
        w.idle(1);
        let extras = shown_at(&w, last).expect("the wheel brings the last row");
        assert!(menu.contains(extras) && shown_at(&w, first).is_none());
        // Its page; the last of it by the keys later. The upper arrow brings the first row back.
        w.run(vec![egui::Event::PointerMoved(extras)]);
        w.idle(1);
        assert!(shown_at(&w, "Архів осцилограми (.zip)…").is_some(), "{:?}", w.shapes.iter().filter_map(|c| if let egui::Shape::Text(t) = &c.shape { Some(t.galley.text().to_string()) } else { None }).collect::<Vec<_>>());
        w.run(vec![egui::Event::PointerMoved(Pos2::new(over.x, menu.top() + 12.0))]);
        w.idle(60);
        assert!(shown_at(&w, first).is_some());
        // The keys: ↓ over every row, each in view; then into the page and to its end.
        let mut w = low_window_with_the_file_menu();
        for (key, ..) in w.app.main_items() {
            w.key(egui::Key::ArrowDown);
            w.idle(1);
            assert!(shown_at(&w, &i18n::tr(key)).is_some(), "{key}");
        }
        w.key(egui::Key::ArrowDown);
        w.idle(1);
        assert!(shown_at(&w, last).is_some());
        w.key(egui::Key::ArrowRight);
        w.key(egui::Key::End);
        w.idle(1);
        assert!(shown_at(&w, "Про програму…").is_some());
        w.key(egui::Key::Enter);
        w.idle(2);
        assert!(w.app.slots.show_about, "Enter runs the row");
    });
}

/// The keys in the File menu at 100 %: ↑ ↓ over the left column and round, → into the right one, ← back, Esc a level at a
/// time; the keys do not turn the record's visors meanwhile.
#[test]
fn the_file_menu_follows_the_keyboard() {
    use egui::Key::{ArrowDown, ArrowLeft, ArrowRight, ArrowUp, Enter, Escape};
    let _lang = i18n::isolate();
    let open = |w: &Win| w.app.ribbon_menu_open(&w.ctx);
    let start = || {
        let mut app = demo(&[]);
        app.mru = vec!["/data/first.cfg".into(), "/data/second.cfg".into()];
        let mut w = Win::over(app);
        w.idle(2);
        let ctx = w.ctx.clone();
        w.app.kt_menu(&ctx, true);
        w.idle(2);
        w
    };
    let mut w = start();
    let visor = w.app.active_doc().unwrap().main_cursor;
    // ↑ from nothing: the last row, its page on the right.
    w.key(ArrowUp);
    w.idle(1);
    assert!(shown_at(&w, "Про програму…").is_some());
    w.key(ArrowRight);
    w.key(ArrowLeft);
    w.key(ArrowRight);
    w.key(Escape);
    w.idle(1);
    assert!(open(&w), "Esc: back in the left column");
    w.key(Escape);
    w.idle(2);
    assert!(!open(&w));
    assert_eq!(w.app.active_doc().unwrap().main_cursor, visor);
    // A row without a page goes to the recent documents; Enter on a row runs it.
    let mut w = start();
    w.key(ArrowDown);
    w.key(ArrowRight);
    w.key(ArrowDown);
    w.key(Enter);
    w.idle(1);
    assert!(!open(&w) && !w.app.slots.show_settings);
    for _ in crate::testkit::patience() {
        if w.app.dlg.alert().is_some() {
            break;
        }
        w.idle(1);
    }
    let alert = w.app.dlg.alert().expect("the second recent document was asked for, and is not there");
    assert!(alert.contains("second"), "{alert}");
    let mut w = start();
    for _ in 0..9 {
        w.key(ArrowDown);
    }
    w.key(Enter);
    w.idle(1);
    assert!(w.app.slots.show_settings && !open(&w), "«Налаштування»");
}

/// One row of the File menu is hot: the pointer's when it moved last, the keys' after a key, in both columns.
#[test]
fn one_row_of_the_file_menu_is_hot() {
    let _lang = i18n::isolate();
    let mut app = demo(&[]);
    app.mru = vec!["/data/first.cfg".into(), "/data/second.cfg".into()];
    let mut w = Win::over(app);
    w.idle(2);
    let ctx = w.ctx.clone();
    w.app.kt_menu(&ctx, true);
    w.idle(2);
    let menu = file_menu(&w);
    // (The right column's own ground has the same grey.)
    let hot = |w: &Win| -> Vec<Pos2> {
        let of = |c: &egui::epaint::ClippedShape| if let egui::Shape::Rect(r) = &c.shape { (r.fill == theme::SUNKEN && r.rect.height() < 60.0 && menu.contains_rect(r.rect)).then(|| r.rect.center()) } else { None };
        w.shapes.iter().filter_map(of).collect()
    };
    let only = |w: &Win, label: &str| {
        let (at, hot) = (shown_at(w, label).expect("the row"), hot(w));
        assert!(hot.len() == 1 && (hot[0].y - at.y).abs() < 6.0, "{label} at {at:?}: {hot:?}");
    };
    let save = shown_at(&w, "Зберегти").unwrap();
    w.run(vec![egui::Event::PointerMoved(save)]);
    w.idle(1);
    only(&w, "Зберегти");
    w.key(egui::Key::ArrowDown);
    only(&w, "Зберегти як…");
    w.run(vec![egui::Event::PointerMoved(save + Vec2::new(3.0, 0.0))]);
    w.idle(1);
    only(&w, "Зберегти");
}

/// The accelerators as egui-winit delivers them: Ctrl+C arrives as `Event::Copy`
/// and Ctrl+V as `Event::Paste` (only with text on the OS clipboard) or
/// nothing but its key-up; Ctrl+Shift does not match; a disabled
/// command's accelerator does nothing.
#[test]
fn shortcuts_as_egui_winit_sends_them() {
    let mut w = Win::new();
    let pending = |w: &Win| w.app.active_doc().unwrap().pending.len();
    w.held = egui::Modifiers::CTRL;
    w.run(vec![egui::Event::Copy]);
    assert!(!w.app.clip.available(), "no channel selected: copy disabled");
    w.app.active_doc_mut().unwrap().selection.insert(app::ChanKey::Analog(0));
    w.held = egui::Modifiers::CTRL | egui::Modifiers::SHIFT;
    w.run(vec![egui::Event::Copy]);
    assert!(!w.app.clip.available(), "Ctrl+Shift+C is not in the table");
    // A slow frame (the software runner): Ctrl already up at its end.
    w.held = egui::Modifiers::NONE;
    w.run(vec![egui::Event::Copy]);
    assert!(w.app.clip.available(), "Ctrl+C copies");
    w.held = egui::Modifiers::CTRL;
    // No text on the OS clipboard: only the key-up comes.
    let up = egui::Event::Key { key: egui::Key::V, physical_key: None, pressed: false, repeat: false, modifiers: egui::Modifiers::CTRL };
    w.run(vec![up.clone()]);
    assert_eq!(pending(&w), 1, "Ctrl+V's key-up pastes");
    w.app.dispatch(app::Command::Undo);
    assert_eq!(pending(&w), 0);
    // The press the window procedure noted (`winkeys`) pastes at once, whatever the clipboard
    // holds, and Ctrl released first or not, the key-up is not a second paste (#26).
    let down = event::key_mod(egui::Key::V, egui::Modifiers::CTRL);
    w.run(vec![down]);
    assert_eq!(pending(&w), 1, "Ctrl+V pastes at the key press");
    // (Undone first, so that a second paste would be enabled.)
    w.app.dispatch(app::Command::Undo);
    assert_eq!(pending(&w), 0);
    w.run(vec![up.clone()]);
    assert_eq!(pending(&w), 0, "the key-up pastes nothing more: the press was the paste");
    // With text there: the paste fires on the press, not again on the key-up.
    w.run(vec![egui::Event::Paste("x".into())]);
    w.run(vec![up]);
    assert_eq!(pending(&w), 1, "pasted once");
    // Ctrl+F6 and Ctrl+F4 change nothing (Ctrl+Tab: `record_keys`).
    w.app.dispatch(app::Command::Demo);
    w.idle(2);
    assert_eq!((w.app.docs.len(), w.app.active), (2, Some(1)));
    w.key(egui::Key::F6);
    w.app.docs[1].set.modified = false;
    w.key(egui::Key::F4);
    w.idle(2);
    assert_eq!((w.app.docs.len(), w.app.active), (2, Some(1)), "nothing moves or closes");
}

/// The pane menu on a caption right-click: «Плаваюче»
/// floats the pane, «Закріплене» docks it back; «У вкладці» is greyed.
#[test]
fn the_pane_menu_floats_and_docks() {
    use docking::Place;
    let mut w = Win::new();
    let f = w.under_caption(PaneId::FREQUENCY);
    w.press(egui::PointerButton::Secondary, Pos2::new(f.left() + 80.0, f.top() - 10.0), Pos2::new(f.left() + 80.0, f.top() - 10.0));
    assert!(w.app.dock.pane_menu.is_some(), "the pane menu opens");
    w.key(egui::Key::ArrowDown);
    w.key(egui::Key::Enter);
    w.idle(2);
    assert!(w.app.dock.pane_menu.is_none());
    assert_eq!(w.app.dock.docks[PaneId::FREQUENCY].place, Place::Floating, "«Плаваюче»");
    // On the floating mini-frame: ↓ ↓ = «Закріплене».
    let fr = w.app.dock.docks[PaneId::FREQUENCY].float_rect.unwrap();
    let at = Pos2::new(fr.left() + 40.0, fr.top() + 8.0);
    w.press(egui::PointerButton::Secondary, at, at);
    assert!(w.app.dock.pane_menu.is_some());
    w.key(egui::Key::ArrowDown);
    w.key(egui::Key::ArrowDown);
    w.key(egui::Key::Enter);
    w.idle(2);
    assert_eq!(w.app.dock.docks[PaneId::FREQUENCY].place, Place::Docked, "«Закріплене»");
}

/// #44 at the lane menu's call site: near the screen's foot the menu's bottom edge lies at the point.
#[test]
fn the_lane_menu_near_the_foot_opens_upward_from_the_point() {
    let mut w = Win::new();
    let at = Pos2::new(300.0, 860.0 - 8.0);
    w.app.lane_menu_serial += 1;
    let serial = w.app.lane_menu_serial;
    w.app.lane_menu = Some(lanes::LaneMenu { serial, doc: w.app.active_doc().unwrap().serial, pos: at, kind: lanes::LaneMenuKind::Channels });
    w.idle(4);
    let menu = w.ctx.memory(|m| m.area_rect(egui::Id::new("fv_lane_menu").with(serial))).expect("the menu shown");
    assert!((menu.bottom() - at.y).abs() <= 0.5, "bottom {} at the point {}", menu.bottom(), at.y);
}

/// A right-click on a group's tab brings it to the front and opens the
/// pane menu for that pane.
#[test]
fn a_tab_right_click_opens_its_pane_menu() {
    let mut w = Win::new();
    let tab = w.app.geo.pane_tab_rects.iter().find(|(p, _)| *p == app::PaneId::CIRCLE).map(|(_, r)| r.center()).expect("the circle tab");
    w.press(egui::PointerButton::Secondary, tab, tab);
    let menu = w.app.dock.pane_menu.as_ref().map(|m| m.1);
    assert_eq!(menu, Some(app::PaneId::CIRCLE), "the tab's pane menu");
    assert!(w.app.geo.pane_tab_rects.iter().any(|(p, _)| *p == app::PaneId::CIRCLE), "still tabbed");
    assert!(w.app.geo.pane_canvas.iter().any(|(p, _)| *p == app::PaneId::CIRCLE), "in front");
}

/// Copy: a picture of the view's client area
/// then the clipboard document; with a diagram focused (a click in it),
/// that diagram's picture alone.
#[test]
fn copy_pictures_the_view_or_the_focused_diagram() {
    use egui::PointerButton::Primary;
    let mut w = Win::new();
    let (full, client) = w.app.geo.view_rects.expect("the view was drawn");
    let stats = full.min + Vec2::new(40.0, 30.0);
    w.press(Primary, stats, stats);
    assert!(!w.app.active_doc().unwrap().selection.is_empty(), "a channel is selected");
    w.app.dispatch(app::Command::Copy);
    assert_eq!(w.app.clip.picture(), Some((client.width().round() as usize, client.height().round() as usize)));
    // `FV_COPY_DUMP=<file.png>` saves the view's picture for a look.
    if let Ok(path) = std::env::var("FV_COPY_DUMP") {
        let c = w.app.view_picture().unwrap();
        let rgba: Vec<u8> = c.px.iter().flat_map(|p| [p[0], p[1], p[2], 255]).collect();
        std::fs::write(path, util::png_rgba(c.w as u32, c.h as u32, &rgba)).unwrap();
    }
    assert!(w.app.clip.get().is_some_and(|t| t.contains("<channels")), "the document follows the picture");
    // Focus the vector diagram.
    let canvas = w.app.geo.pane_canvas.iter().find(|(p, _)| *p == app::PaneId::VECTOR).expect("the vector pane").1;
    w.press(Primary, canvas.center(), canvas.center());
    assert_eq!(w.app.chrome.copy_focus, app::CopyFocus::Diagram(app::PaneId::VECTOR));
    w.app.dispatch(app::Command::Copy);
    assert_eq!(w.app.clip.picture(), Some((canvas.width().round() as usize, canvas.height().round() as usize)));
    assert_eq!(w.app.clip.get(), None, "a diagram copy leaves no document");
    // Back to the view.
    w.press(Primary, stats, stats);
    assert_eq!(w.app.chrome.copy_focus, app::CopyFocus::View);
    w.app.dispatch(app::Command::Copy);
    assert!(w.app.clip.get().is_some());
    // The circle diagram's property grid: the document, no picture.
    w.app.diag.chars_shown = true;
    w.app.dispatch(app::Command::ActivatePane(app::PaneId::CIRCLE));
    w.idle(2);
    let grid = w.app.geo.pane_grid.first().map(|g| g.1).expect("the circle pane's grid");
    let at = grid.center();
    w.press(Primary, at, at);
    assert!(matches!(w.app.chrome.copy_focus, app::CopyFocus::Grid(_)), "{:?}", w.app.chrome.copy_focus);
    w.app.dispatch(app::Command::Copy);
    assert_eq!(w.app.clip.picture(), None, "no picture with the grid focused");
    assert!(w.app.clip.get().is_some_and(|t| t.contains("<channels")), "the document alone");
    // A press in the diagram beside the grid gives the pane the focus.
    let canvas = w.app.geo.pane_canvas.iter().find(|(p, _)| *p == app::PaneId::CIRCLE).expect("the circle canvas").1;
    w.press(Primary, canvas.center(), canvas.center());
    assert_eq!(w.app.chrome.copy_focus, app::CopyFocus::Diagram(app::PaneId::CIRCLE));
}
