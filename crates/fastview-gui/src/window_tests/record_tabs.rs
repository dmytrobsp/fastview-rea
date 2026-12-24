//! The record tabs and their list, the status bar, and the ruler past the record's end.

use super::*;

/// The ruler labels its ticks out to the plot's edge, past the record's
/// end too (the first tick past a record's end is labelled).
#[test]
fn the_ruler_labels_ticks_past_the_record_end() {
    let mut app = demo(&[]);
    let n = app.active_doc().unwrap().osc.time.len();
    // The whole record within the first 25 px.
    app.active_doc_mut().unwrap().xscale = Some(1.0 / (2.0 * n as f64));
    let ctx = egui::Context::default();
    frames_held(&mut app, &ctx, Vec2::new(1320.0, 860.0), vec![vec![]; 2], egui::Modifiers::NONE);
    let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1320.0, 860.0))), time: Some(ctx.input(|i| i.time) + 0.05), ..Default::default() };
    let out = ctx.run(raw, |ctx| app.frame_ui(ctx));
    let labels: Vec<String> = out
        .shapes
        .iter()
        .filter_map(|s| match &s.shape {
            egui::Shape::Text(t) if t.galley.job.sections.first().is_some_and(|f| f.format.color == crate::theme::TEXT) => Some(t.galley.text().to_string()),
            _ => None,
        })
        .filter(|t| t.chars().next().is_some_and(|c| c.is_ascii_digit() || c == '-'))
        .collect();
    let ms = |t: &str| t.trim_end_matches(" мс").replace(' ', "").parse::<f64>().ok();
    let last = labels.iter().filter_map(|t| ms(t)).fold(f64::MIN, f64::max);
    let dur = app.active_doc().unwrap().osc.duration() * 1000.0;
    assert!(last > dur, "a label past the record's {dur} ms: {labels:?}");
}

/// The document strip's ▾ opens the list under it at its left (a popup
/// menu); an entry activates its document and closes the list.
#[test]
fn the_document_list_opens_and_activates() {
    use egui::PointerButton::Primary;
    let mut w = Win::new();
    w.app.dispatch(app::Command::Demo);
    w.idle(3);
    assert_eq!((w.app.docs.len(), w.app.active), (2, Some(1)));
    let tab = w.app.geo.doc_tab_rects[0];
    let area = w.app.geo.mdi_rects[0];
    let arrow = Pos2::new(area.right() - 10.0, tab.top() + 9.0);
    w.press(Primary, arrow, arrow);
    // The first row of the list: 2 px of frame, then 22 px rows.
    let row = Pos2::new(arrow.x + 20.0, tab.top() + 16.0 + 3.0 + 11.0);
    w.press(Primary, row, row);
    assert_eq!(w.app.active, Some(0), "the first document by title");
}

/// The record tabs (design 1): a 23 pt strip with a 3 pt gap, tabs 162 × 19 with 4 pt between, the strip's own
/// line below; a tab per open record.
#[test]
fn record_tabs_are_162_by_19_in_a_23_strip() {
    let mut w = Win { ctx: egui::Context::default(), app: demo(&[app::Command::Demo]), held: egui::Modifiers::NONE };
    w.idle(3);
    let strip = w.app.geo.mdi_strips[0];
    assert_eq!(strip.height(), 23.0);
    assert_eq!(w.app.geo.doc_tab_rects.len(), 2, "a tab per open record");
    for r in &w.app.geo.doc_tab_rects {
        assert_eq!((r.width(), r.height()), (162.0, 19.0));
        assert_eq!(r.top() - strip.top(), 3.0);
        assert_eq!(strip.bottom() - r.bottom(), 1.0, "the strip's 1 pt line under the tabs");
    }
    let (a, b) = (w.app.geo.doc_tab_rects[0], w.app.geo.doc_tab_rects[1]);
    assert_eq!(b.left() - a.right(), 4.0);
}

/// The tabs' layout (the controller's ruling): 162 while they fit, evenly shrunk down to 80, then as many as fit
/// with the active one among them.
#[test]
fn tab_layout_shrinks_then_drops_tabs() {
    assert_eq!(tab_layout(2, 0, 600.0), (0, 2, TAB_W));
    let (f, n, w) = tab_layout(3, 0, 400.0);
    assert_eq!((f, n), (0, 3));
    assert!((80.0..162.0).contains(&w) && 3.0 * w + 2.0 * TAB_GAP <= 400.0 + 1e-3, "{w}");
    let (f, n, w) = tab_layout(12, 0, 380.0);
    assert_eq!((f, n), (0, 4));
    assert!(w >= 80.0 && 4.0 * w + 3.0 * TAB_GAP <= 380.0 + 1e-3);
    // The active tab is always in the window.
    for act in 0..12 {
        let (f, n, _) = tab_layout(12, act, 380.0);
        assert!(f <= act && act < f + n && f + n <= 12, "{act}: {f} {n}");
    }
    assert_eq!(tab_layout(5, 4, 10.0).1, 1, "one tab at least");
    assert_eq!(tab_layout(0, 0, 100.0).1, 0);
}

/// At 1280 × 720 with 2, 3, 6 and 12 records every shown tab lies left of the ▾ button with a real rect, the
/// active tab is shown, and tabs are at least 80 wide.
#[test]
fn record_tabs_fit_left_of_the_list_button() {
    for dpi_step in [96u32, 120, 144, 158, 192] {
    dpi::set(dpi_step);
    for n in [2usize, 3, 6, 12] {
        for act in [0, n - 1] {
            let cmds: Vec<app::Command> = (0..n - 2).map(|_| app::Command::Demo).collect();
            let mut app = demo(&cmds.iter().cloned().chain([app::Command::Demo]).collect::<Vec<_>>());
            app.dispatch(app::Command::ActivateDoc(act));
            let ctx = egui::Context::default();
            for _ in 0..4 {
                frames_held(&mut app, &ctx, Vec2::new(1280.0, 720.0), vec![vec![]], egui::Modifiers::NONE);
            }
            assert_eq!(app.docs.len(), n);
            let btn = app.geo.list_buttons[0];
            let shown: Vec<usize> = (0..n).filter(|&i| app.geo.doc_tab_rects[i].width() > 0.0).collect();
            assert!(!shown.is_empty() && shown.contains(&act), "{dpi_step} dpi {n}/{act}: shown {shown:?}");
            for &i in &shown {
                let r = app.geo.doc_tab_rects[i];
                assert!(r.right() <= btn.left() + 0.5, "{dpi_step} dpi {n}/{act}: tab {i} {r:?} under the button {btn:?}");
                let k = dpi::k();
                assert!(r.width() >= 80.0 * k - 1.0 && r.width() <= 162.0 * k + 1.0, "{dpi_step} dpi {n}: {}", r.width());
            }
            if n <= 2 && dpi_step <= 158 {
                assert_eq!(shown.len(), n, "{dpi_step} dpi: {n} fit; btn {btn:?} rects {:?}", app.geo.doc_tab_rects);
            }
        }
    }
    }
    dpi::set(96);
}

/// The name is shrunk to 85 % and then cut with "…" in the tab's room; a short name is untouched.
#[test]
fn a_record_name_fits_its_tab_or_is_cut() {
    let ctx = egui::Context::default();
    ctx.set_fonts(app_fonts());
    let _ = ctx.run(Default::default(), |_| {});
    let measure = |t: &str, size: f32| ctx.fonts(|f| f.layout_no_wrap(t.to_owned(), egui::FontId::proportional(size), egui::Color32::BLACK).size().x);
    let room = 162.0 - TAB_TEXT_LEFT - TAB_CLOSE_ROOM;
    let short = tab_name_fit(&ctx, "demo.cfg", 12.0, room, false);
    assert_eq!((short.text.as_str(), short.size, short.cut), ("demo.cfg", 12.0, false));
    // A little too wide: it shrinks and shows whole.
    let mut name = String::from("a_record_");
    while measure(&name, 12.0) <= room {
        name.push('x');
    }
    let name = name.as_str();
    let w12 = measure(name, 12.0);
    assert!(w12 > room && w12 < room / 0.9, "the sample is a little too wide: {w12} in {room}");
    let shrunk = tab_name_fit(&ctx, name, 12.0, room, false);
    assert!(!shrunk.cut && shrunk.size < 12.0 && shrunk.size >= 12.0 * 0.85, "{shrunk:?}");
    assert!(measure(&shrunk.text, shrunk.size) <= room);
    // Far too wide: cut with "…" at 85 %, and it fits.
    let long = "a_very_long_record_name_of_a_substation_fault_2026-12-09.cfg";
    let cut = tab_name_fit(&ctx, long, 12.0, room, false);
    assert!(cut.cut && cut.text.ends_with('…') && (cut.size - 12.0 * 0.85).abs() < 1e-3, "{cut:?}");
    assert!(measure(&cut.text, cut.size) <= room && cut.text.len() < long.len());
}

/// The tooltip of a tab shows the record's full name when the name is cut, and nothing when it is not.
#[test]
fn a_cut_record_name_is_the_tabs_tooltip() {
    let long = "a_very_long_record_name_of_a_substation_fault_2026-12-09.cfg";
    let mut w = Win { ctx: egui::Context::default(), app: demo(&[app::Command::Demo]), held: egui::Modifiers::NONE };
    w.idle(3);
    w.app.docs[1].path = Some(std::path::PathBuf::from(long));
    w.idle(2);
    let texts = |w: &mut Win, at: Pos2| {
        w.run(vec![egui::Event::PointerMoved(at)]);
        w.idle(14);
        let t = w.ctx.input(|i| i.time) + 0.05;
        let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1320.0, 860.0))), time: Some(t), ..Default::default() };
        let out = w.ctx.run(raw, |ctx| w.app.frame_ui(ctx));
        out.shapes.iter().filter_map(|s| if let egui::Shape::Text(t) = &s.shape { Some(t.galley.text().to_string()) } else { None }).collect::<Vec<_>>()
    };
    let (short_tab, long_tab) = (w.app.geo.doc_tab_rects[0].center(), w.app.geo.doc_tab_rects[1].center());
    let on_short = texts(&mut w, short_tab);
    assert!(on_short.iter().all(|t| t != long), "no tooltip over a whole name");
    let on_long = texts(&mut w, long_tab);
    assert!(on_long.iter().any(|t| t == long), "the full name in the tooltip: {on_long:?}");
    // The tab itself shows the cut name.
    assert!(on_long.iter().any(|t| t.ends_with('…') && long.starts_with(t.trim_end_matches('…'))));
}

/// On the close button of the active tab with a cut name the tooltip is the close button's, not the name's.
#[test]
fn the_close_button_keeps_its_own_tooltip_on_a_cut_tab() {
    let long = "a_very_long_record_name_of_a_substation_fault_2026-12-09.cfg";
    let mut w = Win { ctx: egui::Context::default(), app: demo(&[app::Command::Demo]), held: egui::Modifiers::NONE };
    w.idle(3);
    let active = w.app.active.unwrap();
    w.app.docs[active].path = Some(std::path::PathBuf::from(long));
    w.idle(2);
    let r = w.app.geo.doc_tab_rects[active];
    let at = Pos2::new(r.right() - 13.0, r.center().y);
    w.run(vec![egui::Event::PointerMoved(at)]);
    w.idle(14);
    let t = w.ctx.input(|i| i.time) + 0.05;
    let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1320.0, 860.0))), time: Some(t), ..Default::default() };
    let out = w.ctx.run(raw, |ctx| w.app.frame_ui(ctx));
    let texts: Vec<String> = out.shapes.iter().filter_map(|s| if let egui::Shape::Text(t) = &s.shape { Some(t.galley.text().to_string()) } else { None }).collect();
    assert!(texts.iter().any(|t| *t == i18n::tr("tab-close")), "the close tooltip: {texts:?}");
    assert!(!texts.iter().any(|t| t == long), "not the name: {texts:?}");
}

/// The close button of the active tab closes its record; a press on another tab activates it, a drag swaps (above).
#[test]
fn the_active_tabs_close_button_closes_it() {
    use egui::PointerButton::Primary;
    let mut w = Win { ctx: egui::Context::default(), app: demo(&[app::Command::Demo]), held: egui::Modifiers::NONE };
    w.idle(3);
    let active = w.app.active.unwrap();
    let other = 1 - active;
    let (serial_other, tab) = (w.app.docs[other].serial, w.app.geo.doc_tab_rects[active]);
    // A press on the inactive tab activates it.
    let at = w.app.geo.doc_tab_rects[other].center();
    w.press(Primary, at, at);
    assert_eq!(w.app.active, Some(other));
    let tab_now = w.app.geo.doc_tab_rects[other];
    assert_ne!(tab, tab_now);
    // Its close button sits at the right end.
    let x = Pos2::new(tab_now.right() - 13.0, tab_now.center().y);
    w.press(Primary, x, x);
    assert_eq!(w.app.docs.len(), 1, "closed");
    assert_ne!(w.app.docs[0].serial, serial_other);
}

/// The status bar is 18 pt high and shows a field per shown visor (and the interval) in the drawing's order, the
/// label before the value, «Готово» at the right end; a kind switched off leaves no gap.
#[test]
fn the_status_bar_draws_the_fields_of_the_shown_visors() {
    let _l = i18n::isolate();
    let mut w = Win::new();
    let d = w.app.active_doc_mut().unwrap();
    d.v_shown = [true, true, false];
    d.hviz[0] = app::HVizir { shown: true, chan: Some(app::ChanKey::Analog(0)), value: 5.0 };
    let paint = |w: &mut Win| {
        w.idle(2);
        let t = w.ctx.input(|i| i.time) + 0.05;
        let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1320.0, 860.0))), time: Some(t), ..Default::default() };
        let out = w.ctx.run(raw, |ctx| w.app.frame_ui(ctx));
        let bar = egui::containers::panel::PanelState::load(&w.ctx, egui::Id::new("status")).expect("the status bar").rect;
        let mut v: Vec<(String, Rect)> = out.shapes.iter().filter_map(|s| if let egui::Shape::Text(t) = &s.shape { Some((t.galley.text().to_string(), t.visual_bounding_rect())) } else { None }).filter(|(_, r)| bar.contains_rect(*r)).collect();
        v.sort_by(|a, b| a.1.left().total_cmp(&b.1.left()));
        (bar, v.into_iter().map(|(t, r)| (t, r.left(), r.right())).collect::<Vec<_>>())
    };
    let (bar, texts) = paint(&mut w);
    assert_eq!(bar.height(), 18.0);
    let names: Vec<&str> = texts.iter().map(|t| t.0.as_str()).collect();
    let at = |p: &str| names.iter().position(|n| n.starts_with(p)).unwrap_or_else(|| panic!("{p} in {names:?}"));
    assert!(at("Верт. візор 1:") < at("Верт. візор 2:") && at("Верт. візор 2:") < at("Верт. інтервал:") && at("Верт. інтервал:") < at("Г. візор 1:"), "{names:?}");
    assert!(!names.iter().any(|n| n.starts_with("Верт. візор 3") || n.starts_with("Г. візор 2") || n.starts_with("Г. інтервал")), "{names:?}");
    assert_eq!(*names.last().unwrap(), "Готово");
    assert!(texts.last().unwrap().2 > bar.right() - 40.0, "at the right end");
    let first = &texts[0];
    assert!((first.1 - 18.0).abs() <= 1.5, "the first label 18 in (the glyph's own bearing): {}", first.1);
    // Hiding the vertical interval closes its gap.
    let before = texts[at("Г. візор 1:")].1;
    w.app.chrome.status_hidden[crate::statusbar::FieldKind::VInterval.index()] = true;
    let (_, texts) = paint(&mut w);
    let after = texts.iter().find(|t| t.0.starts_with("Г. візор 1:")).unwrap().1;
    assert!(after < before - 50.0, "{before} -> {after}");
    assert!(!texts.iter().any(|t| t.0.starts_with("Верт. інтервал")));
    // English.
    i18n::set_language("en");
    let (_, texts) = paint(&mut w);
    assert!(texts.iter().any(|t| t.0.starts_with("Vert. visor 1:")) && texts.last().unwrap().0 == "Ready", "{texts:?}");
}

/// The right-click menu lists the seven kinds; a click toggles one and the menu stays.
#[test]
fn the_status_menu_follows_the_new_field_set() {
    use egui::PointerButton::{Primary, Secondary};
    let _l = i18n::isolate();
    let mut w = Win::new();
    let at = Pos2::new(300.0, 860.0 - 8.0);
    w.press(Secondary, at, at);
    w.idle(2);
    assert!(w.app.chrome.status_menu.is_some());
    let menu = w.ctx.memory(|m| m.area_rect(egui::Id::new("fv_status_menu"))).expect("the menu shown");
    assert!((menu.bottom() - at.y).abs() <= 0.5, "opened upward from the point");
    // The title band, then seven 22-high rows: the fourth is the vertical interval.
    let row = Pos2::new(menu.center().x, menu.top() + 3.0 + 19.0 + 3.0 * 22.0 + 11.0);
    w.press(Primary, row, row);
    assert_eq!(w.app.chrome.status_hidden, [false, false, false, true, false, false, false]);
    assert!(w.app.chrome.status_menu.is_some(), "the menu stays");
    w.key(egui::Key::Escape);
    assert!(w.app.chrome.status_menu.is_none());
    // Restored from the new key (its writing is `statusbar`'s test); the older key still reads.
    w.app.chrome.status_hidden = [false; 7];
    w.app.store.view.insert("Workspace/StatusBar/HiddenFields".into(), "vi".into());
    w.app.restore_workspace();
    assert_eq!(w.app.chrome.status_hidden, [false, false, false, true, false, false, false]);
    w.app.store.view.remove("Workspace/StatusBar/HiddenFields");
    w.app.store.view.insert("Workspace/StatusBar/Hidden".into(), "32838".into());
    w.app.restore_workspace();
    assert_eq!(w.app.chrome.status_hidden, [true; 7], "an old file: the six panes hidden hides every field");
}

/// Document tabs (tabbed groups, tab swap on): the second
/// tab dragged over the first swaps with it and is in front; dragged
/// out of the strip into the view it starts a second, vertical group
/// (no menu asks which way: a new group goes beside the first),
/// each group showing its own document; a press in the other group's
/// view activates its document; the tab dragged back onto the first
/// group's strip joins it and the groups are one again.
#[test]
fn a_document_tab_dragged_over_another_swaps_with_it() {
    let mut w = Win { ctx: egui::Context::default(), app: demo(&[app::Command::Demo]), held: egui::Modifiers::NONE };
    w.idle(3);
    let serials = |w: &Win| w.app.docs.iter().map(|d| d.serial).collect::<Vec<_>>();
    let before = serials(&w);
    assert_eq!(w.app.geo.doc_tab_rects.len(), 2);
    let ev = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
    let drag = |w: &mut Win, from: Pos2, to: Pos2| {
        w.run(vec![egui::Event::PointerMoved(from), ev(from, true)]);
        for k in 1..=6 {
            w.run(vec![egui::Event::PointerMoved(from + (to - from) * (k as f32 / 6.0))]);
        }
        w.run(vec![ev(to, false)]);
        w.idle(2);
    };
    let (a, b) = (w.app.geo.doc_tab_rects[0], w.app.geo.doc_tab_rects[1]);
    drag(&mut w, b.center(), Pos2::new(a.left() + 8.0, a.center().y));
    assert_eq!(serials(&w), [before[1], before[0]]);
    assert_eq!(w.app.active, Some(0), "the dragged tab in front");
    let a = w.app.geo.doc_tab_rects[0];
    drag(&mut w, a.center(), a.center() + Vec2::new(0.0, 300.0));
    assert_eq!(w.app.group_count(), 2, "out of the strip: a new group");
    let moved = w.app.active.expect("the moved document active");
    assert_eq!((w.app.docs[moved].serial, w.app.docs[moved].mdi_group), (before[1], 1));
    let (g0, g1) = (w.app.geo.mdi_rects[0], w.app.geo.mdi_rects[1]);
    let wins = &w.app.geo.mdi_wins;
    assert!(wins[0].right() == wins[1].left() && g0.top() == g1.top(), "side by side: {wins:?}");
    // Both views drawn: the first group's tab is laid out too.
    let other = 1 - moved;
    assert!(g0.contains(w.app.geo.doc_tab_rects[other].center()) && g1.contains(w.app.geo.doc_tab_rects[moved].center()));
    let p = Pos2::new(g0.center().x, g0.bottom() - 60.0);
    w.run(vec![egui::Event::PointerMoved(p), ev(p, true)]);
    w.run(vec![ev(p, false)]);
    w.idle(2);
    assert_eq!(w.app.active, Some(other), "a press in the other group's view");
    let t = w.app.geo.doc_tab_rects[moved];
    // Left of the 40 px hot zone at the group's right edge.
    let onto = Pos2::new(w.app.geo.mdi_strips[0].right() - 100.0, w.app.geo.mdi_strips[0].center().y);
    drag(&mut w, t.center(), onto);
    assert_eq!(w.app.group_count(), 1, "back onto the first strip: one group");
    assert_eq!(w.app.docs[w.app.active.unwrap()].serial, before[1]);
}

/// A right-click on a document tab activates it and shows no menu.
#[test]
fn a_right_click_on_a_document_tab_activates_it() {
    use egui::PointerButton::Secondary;
    let mut w = Win { ctx: egui::Context::default(), app: demo(&[app::Command::Demo]), held: egui::Modifiers::NONE };
    w.idle(3);
    let other = 1 - w.app.active.unwrap();
    let at = w.app.geo.doc_tab_rects[other].center();
    w.press(Secondary, at, at);
    assert_eq!(w.app.active, Some(other));
    assert!(!w.ctx.memory(|m| m.any_popup_open()), "no menu");
}

/// #396: a right-click on the group's other tab while a left-button drag runs in the view does not switch the
/// tab (the drag would be left waiting in a hidden record); with no drag it still does.
#[test]
fn a_right_click_on_a_tab_mid_drag_leaves_the_drag_in_its_view() {
    use egui::PointerButton::{Primary, Secondary};
    let mut w = Win { ctx: egui::Context::default(), app: demo(&[app::Command::Demo]), held: egui::Modifiers::NONE };
    w.idle(3);
    let first = w.app.active.unwrap();
    let other = 1 - first;
    let tab = w.app.geo.doc_tab_rects[other].center();
    let (_, client) = w.app.geo.view_rects.expect("the view was drawn");
    let d = &w.app.docs[first];
    let rows = lanes::lane_layout(d);
    let pps = oscgeom::px_per_sample() * d.xscale.unwrap();
    let plot = Pos2::new(client.left() + w.app.geo.view_left + (60.0 * pps).trunc() as f32 + 3.0, client.top() + rows[0].h / 2.0);
    w.app.drags.rect_zoom = app::RectZoom::Armed;
    let ev = |button, pos, pressed| egui::Event::PointerButton { pos, button, pressed, modifiers: Default::default() };
    w.run(vec![egui::Event::PointerMoved(plot)]);
    w.run(vec![ev(Primary, plot, true)]);
    w.run(vec![egui::Event::PointerMoved(plot + Vec2::new(10.0, 10.0))]);
    assert!(matches!(w.app.drags.rect_zoom, app::RectZoom::Dragging { .. }), "a zoom-rectangle drag is under way");
    w.run(vec![egui::Event::PointerMoved(tab)]);
    w.run(vec![ev(Secondary, tab, true)]);
    w.run(vec![ev(Secondary, tab, false)]);
    w.idle(2);
    assert_eq!(w.app.active, Some(first), "the right-click did not switch the tab mid-drag");
    w.run(vec![ev(Primary, tab, false)]);
    w.idle(2);
    assert_eq!(w.app.drags.rect_zoom, app::RectZoom::Off, "the release ended the drag");
    w.press(Secondary, tab, tab);
    assert_eq!(w.app.active, Some(other), "without a drag the right-click switches");
}
