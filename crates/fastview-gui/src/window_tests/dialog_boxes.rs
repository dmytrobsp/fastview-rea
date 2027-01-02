//! The dialogs over the window: they fit the work area, take Tab, Enter and Escape, and keep the input from what is under
//! them.

use super::*;

/// How a test opens a dialog on the demo record; the path is an empty folder of the test's own, for the finder.
type OpenDialog = fn(&mut App, &std::path::Path);

/// A way to open each of the program's dialogs on the demo record, by name.
fn every_dialog() -> Vec<(&'static str, OpenDialog)> {
    use app::Command as C;
    let dialogs: Vec<(&str, OpenDialog)> = vec![
        ("diagram comment", |a, _| a.slots.comment_edit = Some(crate::comments::CommentEdit { idx: 0, text: "x".into() })),
        ("channels", |a, _| a.dispatch(C::ChannelsDialog)),
        ("header comment text", |a, _| a.dlg.hdr_edit = Some(crate::recdlg::HdrEdit { text: "x".into() })),
        ("names encoding", |a, _| {
            let doc = a.docs[0].serial;
            a.dlg.names_offers.push_back(crate::recdlg::NamesOffer { doc, choice: fvb_core::comtrade::Encoding::Cp1251, rows: vec![(fvb_core::comtrade::Encoding::Cp1251, "cp1251", "Ua".into())] });
        }),
        ("ratios", |a, _| a.dispatch(C::Coefficients)),
        ("display limits", |a, _| {
            let d = a.active_doc_mut().unwrap();
            d.selection = (0..d.chans.len()).map(app::ChanKey::Analog).collect();
            a.dlg.limits = crate::limits_dlg::LimitsDlg::of(&a.docs[0]);
            assert!(a.dlg.limits.is_some());
        }),
        ("settings", |a, _| a.dispatch(C::Settings)),
        ("record parameters", |a, _| a.dispatch(C::FileParams)),
        ("channel map", |a, _| a.dispatch(C::ChannelMap)),
        // Ours off Windows (on Windows the system's windows, which open nothing here).
        ("print", |a, _| a.dispatch(C::Print)),
        ("page setup", |a, _| a.dispatch(C::PageSetup)),
        ("save as PDF", |a, _| a.dispatch(C::SavePdf)),
        ("about", |a, _| a.dispatch(C::About)),
        ("quick analysis", |a, _| a.dispatch(C::QuickAnalysis)),
        // The finder on the test's empty folder (not the user's documents: it scans its folder).
        ("finder", |a, dir| {
            a.store.view.insert("FileFinder/Path".into(), dir.to_string_lossy().into_owned());
            a.open_finder();
        }),
        ("add formula", |a, _| a.open_formula_dlg()),
        ("windows", |a, _| a.open_windows_dialog()),
        ("large record", |a, _| {
            let size = fvb_core::comtrade::RecordSize { samples: 3_000_000, analog: 96, digital: 64 };
            a.large.asking.push_back((std::path::PathBuf::from("a-long-enough-record-name.cfg"), size));
        }),
        ("delete channels", |a, _| {
            a.append_computed(&[("X".into(), "Ua*2".into())]).unwrap();
            a.ask_delete(0, &[app::ChanKey::Analog(0)]);
            assert!(a.dlg.delete.is_some());
        }),
        ("colour", |a, _| a.slots.color_dialog = Some(egui::Color32::from_rgb(10, 20, 30))),
        ("pair", |a, _| {
            let names: Vec<String> = a.docs[0].osc.analog.iter().map(|c| c.id.clone()).collect();
            a.diag.pair_dlg = Some(crate::diagram_ui::PairDialog { pane: PaneId::DIFFERENTIAL, diff: true, pairs: Vec::new(), a: Some(names[0].clone()), b: Some(names[1].clone()), sel: None, list_focus: false });
        }),
    ];
    dialogs
}

/// #460: every dialog fits the work area at every display scale. Each dialog opened on a 1366 px wide screen 768 px
/// high (and its 728 px work area above a task bar) at 100 / 125 / 150 / 165 % lies inside it, its caption and ✕
/// too; a client taller than the room scrolls (`FV_DLG_FIT=1` prints each dialog's window).
#[test]
fn every_dialog_fits_the_work_area_at_every_scale() {
    let dialogs = every_dialog();
    // Removed when the test ends, a panic included.
    let finder = tempfile::tempdir().unwrap();
    let show = std::env::var_os("FV_DLG_FIT").is_some();
    let mut bad = Vec::new();
    for &(name, open) in &dialogs {
        for dpi in [96u32, 120, 144, 158] {
            for h in [768.0f32, 728.0] {
                dpi::set(dpi);
                let mut app = demo(&[]);
                open(&mut app, finder.path());
                let ctx = egui::Context::default();
                let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(1366.0, h));
                frames(&mut app, &ctx, screen.size(), vec![vec![]; 8]);
                let mut seen: Vec<egui::Id> = ctx.data(|d| d.get_temp::<(u64, Vec<egui::Id>, Vec<egui::Id>)>(egui::Id::new("fv_dlg_seen"))).map(|v| v.1).unwrap_or_default();
                // «Про програму» is a fixed 630 × 400 card of its own.
                seen.push(egui::Id::new("fv_about"));
                let wins: Vec<Rect> = seen.iter().filter_map(|&id| ctx.memory(|m| m.area_rect(id))).collect();
                if show {
                    eprintln!("{name}: {dpi} dpi, {h} px: {wins:?}");
                }
                for w in wins {
                    if !screen.expand(0.5).contains_rect(w) {
                        bad.push(format!("{name} at {dpi} dpi, {h} px: {w:?}"));
                    }
                }
            }
        }
    }
    dpi::set(96);
    assert!(bad.is_empty(), "outside the work area: {bad:#?}");
}

/// The every-dialog tests open the finder on a folder of the test's own, which goes when the test ends: no folder
/// shared by two test runs at once, none left in the temporary folder.
#[test]
fn the_every_dialog_finder_scans_a_folder_of_the_tests_own() {
    let (_, open) = every_dialog().into_iter().find(|(n, _)| *n == "finder").unwrap();
    let finder = tempfile::tempdir().unwrap();
    let dir = finder.path().to_path_buf();
    let mut app = demo(&[]);
    open(&mut app, &dir);
    assert_eq!(app.store.view.get("FileFinder/Path").map(std::path::PathBuf::from), Some(dir.clone()));
    drop(finder);
    assert!(!dir.exists(), "removed");
}

/// #460: in every dialog whose client scrolls at 165 % on a 728 px and a 560 px work area (the record parameters,
/// the program settings, the ratios, quick analysis, the pair dialog, the two comment
/// texts; save as PDF first scrolls on 400 px and is taken there too), Tab and Shift+Tab give the focus to the stop they move to, which keeps it, and bring it into the
/// dialog's view: round the ring both ways (forward after the client is wheeled to its end), in every pass after
/// the key the focus is that stop's, and once the scroll has landed the stop lies inside the dialog below its
/// caption (a stop taller than the view, from its top). Stops below and above the view are reached, the finder's folder
/// tree and the add-formula dialog's function tree among them (#472).
#[test]
fn tab_keeps_the_focus_and_brings_it_into_a_scrolled_dialogs_view() {
    dpi::set(158);
    let tab = |shift: bool| vec![event::key_mod(egui::Key::Tab, if shift { egui::Modifiers::SHIFT } else { egui::Modifiers::NONE })];
    let (mut below, mut above) = (0, 0);
    let mut scrolled: Vec<String> = Vec::new();
    let mut trees = std::collections::HashSet::new();
    let finder = tempfile::tempdir().unwrap();
    for h in [728.0f32, 560.0, 400.0] {
        for (name, open) in every_dialog() {
            // 400 px only for the dialog that first scrolls there (save as PDF), to keep the test short.
            if h < 500.0 && name != "save as PDF" {
                continue;
            }
            let name = format!("{name} at {h} px");
            let mut app = demo(&[]);
            open(&mut app, finder.path());
            let ctx = egui::Context::default();
            let size = Vec2::new(1366.0, h);
            frames(&mut app, &ctx, size, vec![vec![]; 8]);
            // The tallest dialog shown, below its caption.
            let win = || {
                let seen: Vec<egui::Id> = ctx.data(|d| d.get_temp::<(u64, Vec<egui::Id>, Vec<egui::Id>)>(egui::Id::new("fv_dlg_seen"))).map(|v| v.1).unwrap_or_default();
                let r = seen.iter().filter_map(|&id| ctx.memory(|m| m.area_rect(id))).max_by(|a, b| a.height().total_cmp(&b.height()))?;
                Some(Rect::from_min_max(Pos2::new(r.left(), r.top() + dialogs::caption_h()), r.max))
            };
            // Only a dialog that fills the work area's height scrolls (the system's print windows draw nothing here),
            // and only one with tab stops is Tabbed (the channel list has none: its rows scroll in the list).
            if win().is_none_or(|w| w.height() < size.y - 8.0 - dialogs::caption_h()) {
                continue;
            }
            let before = ctx.data(|d| d.get_temp::<(egui::Id, u64)>(egui::Id::new("fv_tabbed_to")));
            frames(&mut app, &ctx, size, vec![tab(false), vec![]]);
            if ctx.data(|d| d.get_temp::<(egui::Id, u64)>(egui::Id::new("fv_tabbed_to"))) == before {
                continue;
            }
            scrolled.push(name.clone());
            for shift in [true, false] {
                if !shift {
                    let w = win().unwrap();
                    let at = Pos2::new(w.left() + 6.0, w.center().y);
                    let wheel = event::wheel(-10.0, egui::Modifiers::NONE);
                    frames(&mut app, &ctx, size, vec![vec![egui::Event::PointerMoved(at), wheel], vec![], vec![], vec![egui::Event::PointerGone], vec![]]);
                }
                for step in 0..30 {
                    // Between passes `read_response` reports the pass before the last: after the key's pass it gives the
                    // place the stop had before the key; after the fourth pass, its place once scrolled.
                    let mut target = None;
                    for (k, events) in [tab(shift), vec![], vec![], vec![]].into_iter().enumerate() {
                        frames(&mut app, &ctx, size, vec![events]);
                        let at = format!("{name}, shift {shift}, step {step}, pass {k}");
                        if k == 0 {
                            let pass = ctx.cumulative_pass_nr();
                            target = ctx.data(|d| d.get_temp::<(egui::Id, u64)>(egui::Id::new("fv_tabbed_to"))).filter(|t| t.1 + 1 == pass).map(|t| t.0);
                        }
                        let to = target.unwrap_or_else(|| panic!("{at}: Tab moved to no stop"));
                        if k == 3 && ["finder_tree", "af_tree"].iter().any(|t| to == egui::Id::new(t)) {
                            trees.insert(to);
                        }
                        assert_eq!(ctx.memory(|m| m.focused()), Some(to), "{at}: the stop Tab moved to has the focus");
                        let r = ctx.read_response(to).map(|r| r.rect).unwrap_or_else(|| panic!("{at}: the stop is not drawn"));
                        let w = win().unwrap().expand(0.5);
                        if k == 0 {
                            below += usize::from(r.bottom() > w.bottom());
                            above += usize::from(r.top() < w.top());
                        } else if k == 3 {
                            // A stop taller than the view (a long multi-line edit) shows from its top.
                            let shown = if r.height() > w.height() { (w.top()..=w.top() + 8.0).contains(&r.top()) } else { w.contains_rect(r) };
                            assert!(shown, "{at}: the focused stop {r:?} lies outside the dialog's view {w:?}");
                        }
                    }
                }
            }
        }
    }
    assert_eq!(trees.len(), 2, "both trees were Tabbed into a scrolled view: {scrolled:?}");
    for want in ["record parameters", "settings", "quick analysis", "pair", "finder", "add formula"] {
        assert!(scrolled.contains(&format!("{want} at 560 px")), "{want} scrolls at 560 px and was Tabbed: {scrolled:?}");
    }
    assert!(scrolled.contains(&"save as PDF at 400 px".to_string()), "save as PDF scrolls at 400 px and was Tabbed: {scrolled:?}");
    assert!(scrolled.contains(&"record parameters at 728 px".to_string()), "{scrolled:?}");
    assert!(below > 0 && above > 0, "Tab reached stops below and above the view ({below} below, {above} above)");
    dpi::set(96);
}

/// #318: the About box stays reachable by keys: F10 → «F» (the application menu) → «X» («Додатково»)
/// → «B» («Про програму…»).
#[test]
fn the_about_box_opens_from_the_keyboard() {
    let mut app = demo(&[]);
    let ctx = egui::Context::default();
    let size = Vec2::new(1320.0, 860.0);
    let key = |key| vec![event::key(key)];
    frames(&mut app, &ctx, size, vec![vec![], key(egui::Key::F10), vec![]]);
    frames(&mut app, &ctx, size, vec![key(egui::Key::F), vec![], vec![]]);
    assert_eq!(app.chrome.keytips.level, Some(keytips::Level::AppMenu));
    frames(&mut app, &ctx, size, vec![key(egui::Key::X), vec![], vec![]]);
    assert!(!app.slots.show_about);
    assert_eq!(app.chrome.keytips.level, Some(keytips::Level::AppMenu), "«X» shows the page and stays in the menu's level");
    frames(&mut app, &ctx, size, vec![key(egui::Key::B), vec![], vec![]]);
    assert!(app.slots.show_about, "the About box opened");
}

/// No help UI (#56, the user's decision): «Параметри сторінки» shows no Help button, and the «?»
/// button is gone (#318). Our page setup is drawn here (Linux, macOS); Windows' is the system's,
/// asked for without its Help button.
#[cfg(not(windows))]
#[test]
fn there_is_no_help_ui() {
    let mut app = demo(&[]);
    app.dispatch(app::Command::Print);
    app.dispatch(app::Command::PageSetup);
    let ctx = egui::Context::default();
    let size = Vec2::new(1320.0, 860.0);
    frames(&mut app, &ctx, size, vec![vec![]; 3]);
    let raw = next_input(&ctx, size, vec![]);
    let out = ctx.run(raw, |ctx| app.frame_ui(ctx));
    let texts: Vec<String> = out
        .shapes
        .iter()
        .filter_map(|s| match &s.shape {
            egui::Shape::Text(t) => Some(t.galley.text().to_string()),
            _ => None,
        })
        .collect();
    assert!(app.page_setup_is_up(), "Page Setup is up");
    assert!(texts.iter().any(|t| *t == crate::i18n::tr("btn-cancel")), "its buttons are drawn: {texts:?}");
    assert!(!texts.iter().any(|t| t.contains("Довідка")), "no «Довідка»: {texts:?}");
}

/// A dialog taller than the work area hangs from its top
/// («Відображення каналів» at 1280 × 800).
#[test]
fn a_tall_dialog_keeps_its_caption_on_the_screen() {
    let mut app = demo(&[]);
    app.open_channels_dialog();
    let ctx = egui::Context::default();
    frames_held(&mut app, &ctx, Vec2::new(1280.0, 752.0), vec![vec![]; 6], egui::Modifiers::NONE);
    let list = app.dlg.channels.as_ref().and_then(|s| s.origin).expect("the dialog drawn");
    // Its caption (25 px), the 1 px frame and the 28 px strip of the «Форматування» toggle above the headers.
    assert_eq!(list.y, 26.0 + 28.0, "the window from row 0");
    assert_eq!(dialogs::work_area_fit(Pos2::new(500.0, -13.0), Vec2::new(360.0, 780.0), Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 752.0))), Pos2::new(500.0, 0.0));
    assert_eq!(dialogs::work_area_fit(Pos2::new(1000.0, 600.0), Vec2::new(360.0, 200.0), Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 752.0))), Pos2::new(918.0, 550.0), "right and bottom edges inside first");
}

/// The dialogs are all modal: while one is up the view
/// (and the rest of the main window) gets no pointer or key input,
/// whether the pointer is over the dialog or beside it.
#[test]
fn the_view_ignores_input_while_a_dialog_is_up() {
    let at = Pos2::new(420.0, 470.0);
    let mut w = Win::new();
    w.app.slots.color_dialog = Some(egui::Color32::RED);
    w.idle(3);
    let win = w.ctx.memory(|m| m.area_rect(egui::Id::new(crate::i18n::tr("color-title")))).expect("the colour dialog");
    assert!(!win.contains(at));
    let before = w.view_state();
    // Beside the dialog, on its colour plane, on its right margin.
    for p in [at, win.center(), Pos2::new(win.right() - 3.0, win.center().y)] {
        w.poke(p);
        assert!(w.app.slots.color_dialog.is_some());
    }
    assert_eq!(w.view_state(), before, "input reached the view under the dialog");
    assert!(w.app.slots.color_dialog.is_some());
    // Sanity: without the dialog the same input does reach the view.
    w.app.slots.color_dialog = None;
    w.idle(3);
    w.poke(at);
    assert_ne!(w.view_state(), before);
}

/// The same for the other dialogs: input beside them never reaches the
/// view, also with a page setup nested over the print dialog (ours: Linux, macOS; Windows' print window and page
/// setup are the system's, which disable the frame themselves).
#[test]
fn the_view_ignores_input_beside_any_dialog() {
    use app::Command as C;
    let mut all = vec![vec![C::Settings], vec![C::ChannelsDialog], vec![C::Coefficients], vec![C::FileParams]];
    if cfg!(not(windows)) {
        all.extend([vec![C::Print], vec![C::Print, C::PageSetup]]);
    }
    for cmds in all {
        let mut w = Win::new();
        let before = w.view_state();
        for c in &cmds {
            w.app.dispatch(c.clone());
            w.idle(3);
        }
        assert!(w.app.slots.modal_up, "{cmds:?}: a dialog is up");
        let windows: Vec<Rect> = w.ctx.memory(|m| {
            let ids = m.areas().visible_layer_ids();
            ids.iter().filter(|l| l.order >= egui::Order::Middle).filter_map(|l| m.area_rect(l.id)).filter(|r| r.width() < 1300.0).collect()
        });
        let free = [Pos2::new(420.0, 470.0), Pos2::new(300.0, 780.0), Pos2::new(560.0, 330.0), Pos2::new(250.0, 600.0)]
            .into_iter()
            .find(|p| !windows.iter().any(|r| r.expand(4.0).contains(*p)))
            .expect("a point of the view beside the dialogs");
        w.poke(free);
        assert_eq!(w.view_state(), before, "{cmds:?}: input reached the view");
        assert!(w.app.slots.modal_up, "{cmds:?}: the dialog stays up");
    }
}

/// Tab into a dialog's edit selects its text, so typing replaces it
/// (Tab into the formula window's name, «0» → 0, not «abc0»).
#[test]
fn tab_into_an_edit_selects_its_text() {
    let mut w = Win::new();
    w.app.open_formula_dlg();
    w.app.slots.formula_dlg.as_mut().unwrap().name = "abc".into();
    w.idle(3);
    let name = egui::Id::new("af_name");
    for _ in 0..20 {
        w.key(egui::Key::Tab);
        w.idle(1);
        if w.ctx.memory(|m| m.has_focus(name)) {
            break;
        }
    }
    assert!(w.ctx.memory(|m| m.has_focus(name)), "Tab reached the name");
    w.run(vec![egui::Event::Text("0".into())]);
    w.idle(1);
    assert_eq!(w.app.slots.formula_dlg.as_ref().map(|d| d.name.as_str()), Some("0"));
}

/// A popup item chosen with Enter opens its dialog, which does not take
/// that Enter as its own button (the circle's «Канали», «Створити пару…»).
#[test]
fn a_menu_enter_does_not_reach_the_dialog_it_opens() {
    let mut w = Win::new();
    w.app.dispatch(app::Command::ActivatePane(crate::app::PaneId::CIRCLE));
    w.idle(2);
    let at = w.app.insts[crate::app::PaneId::CIRCLE].toolbar.expect("the circle").left_top() + Vec2::new(30.0, 20.0);
    w.press(egui::PointerButton::Primary, at, at);
    assert!(w.app.diag.menu.is_some(), "the list open");
    w.key(egui::Key::ArrowDown);
    w.key(egui::Key::Enter);
    w.idle(2);
    assert!(w.app.diag.pair_dlg.is_some(), "the dialog stays open");
}

/// Opening «Швидкий аналіз» and leaving it with Esc does not mark
/// the record modified (no question at the close).
#[test]
fn the_quick_sheet_cancelled_leaves_the_record_unmodified() {
    let mut w = Win::new();
    w.app.docs.iter_mut().for_each(|d| d.set.modified = false);
    let ai = w.app.active.unwrap();
    w.idle(1);
    w.app.dispatch(app::Command::QuickAnalysis);
    w.idle(3);
    assert!(w.app.quick_open);
    w.key(egui::Key::Escape);
    w.idle(2);
    assert!(!w.app.quick_open);
    assert!(!w.app.docs[ai].set.modified);
}

/// A message box is modal: with one up Ctrl+C / Ctrl+V do nothing to the document.
#[test]
fn no_shortcuts_under_a_message_box() {
    let mut w = Win::new();
    let ai = w.app.active.unwrap();
    w.app.docs[ai].selection = [app::ChanKey::Analog(0)].into_iter().collect();
    w.app.dlg.push_alert_icon("Повідомлення.", dialogs::MsgIcon::Exclamation);
    w.idle(2);
    w.run(vec![egui::Event::Copy]);
    w.idle(1);
    assert!(!w.app.clip.available(), "nothing copied");
    assert!(!w.app.dlg.alerts.is_empty(), "the box is still up");
}

/// A message box that comes up over an open list of a diagram's toolbar closes the list, and the keys are the box's.
#[test]
fn a_message_box_closes_a_diagrams_list() {
    let mut w = Win::new();
    w.app.dispatch(app::Command::ActivatePane(PaneId::VECTOR));
    w.idle(2);
    let bar = w.app.insts[PaneId::VECTOR].toolbar.expect("the toolbar drawn");
    let at = bar.left_top() + Vec2::new(24.0, 20.0);
    w.press(egui::PointerButton::Primary, at, at);
    assert!(w.app.diag.menu.is_some(), "«Канали» open");
    w.app.dlg.push_alert("Повідомлення.");
    w.idle(2);
    assert!(w.app.diag.menu.is_none() && !w.app.dlg.alerts.is_empty(), "the list closes");
    w.key(egui::Key::Enter);
    w.idle(1);
    assert!(w.app.dlg.alerts.is_empty(), "Enter is the box's");
}

/// Enter in an open drop-down picks its highlighted item and the
/// dialog stays (the quick-analysis sheet's arm combos; Enter used to run
/// the dialog's default button).
#[test]
fn enter_in_an_open_drop_down_picks_and_keeps_the_dialog() {
    use egui::PointerButton::Primary;
    let mut w = Win::new();
    w.app.dispatch(app::Command::FileParams);
    // The window settles where it is centred after its first frames.
    w.idle(5);
    let combo = w.ctx.read_response(egui::Id::new("fv_codepage")).expect("the encoding combo").rect.center();
    let before = w.app.docs[w.app.active.unwrap()].codepage;
    w.press(Primary, combo, combo);
    w.held = egui::Modifiers::NONE;
    w.key(egui::Key::ArrowUp);
    w.key(egui::Key::Enter);
    w.idle(2);
    assert!(w.app.slots.show_file_params, "the dialog stays");
    assert_ne!(w.app.docs[w.app.active.unwrap()].codepage, before, "the item above picked");
    // Closed, Enter is the dialog's again.
    w.key(egui::Key::Enter);
    w.idle(2);
    assert!(!w.app.slots.show_file_params);
}

/// Windows' dialog keys: Enter is the default button, Esc cancels; Enter on a
/// message box over the dialog closes only the box.
#[test]
fn dialogs_take_enter_and_escape() {
    let mut w = Win::new();
    w.app.dispatch(app::Command::FileParams);
    w.idle(3);
    w.app.dlg.file_params.as_mut().unwrap().rate_text = "x".into();
    w.key(egui::Key::Enter);
    assert!(w.app.dlg.file_params.is_some() && w.app.dlg.alerts.len() == 1, "the button refused with a message");
    w.key(egui::Key::Enter);
    w.idle(1);
    assert!(w.app.dlg.alerts.is_empty() && w.app.dlg.file_params.is_some(), "the box closes, the dialog stays");
    assert!(w.ctx.memory(|m| m.focused()).is_some(), "the refused field has the focus (CDataExchange::Fail)");
    w.key(egui::Key::Escape);
    w.idle(1);
    assert!(!w.app.slots.show_file_params && w.app.dlg.alerts.is_empty(), "Esc cancels");
}

/// A load in flight with the progress dialog up is modal: the frame takes no input while it is
/// shown, though the window itself keeps painting (it never waits for the loader).
#[test]
fn a_big_load_in_flight_blocks_the_frames_input() {
    let mut w = Win::new();
    w.idle(3);
    assert!(!w.app.slots.modal_up);
    let _tx = w.app.test_hold_loading();
    w.idle(3);
    assert!(w.app.slots.modal_up, "the loading dialog is up: the frame is modal");
    let at = w.view_state();
    w.key(egui::Key::ArrowRight);
    assert_eq!(w.view_state(), at, "the view takes no key while the load runs");
}

/// So is the save of a long record (#596): the window goes on painting, the bar and «Скасувати» are there, nothing else is taken.
/// Esc, and a click on the button, end it.
#[test]
fn a_save_in_flight_blocks_the_frames_input() {
    for by_click in [false, true] {
        let mut w = Win::new();
        w.idle(3);
        let (held, over) = w.app.test_hold_saving();
        w.idle(3);
        assert!(w.app.slots.modal_up, "the frame is modal");
        let (at, n) = (w.view_state(), w.app.docs.len());
        w.key(egui::Key::ArrowRight);
        w.key(egui::Key::Delete);
        assert_eq!((w.view_state(), w.app.docs.len(), w.app.docs[0].undo.len()), (at, n, 0), "no key");
        let cancel = i18n::tr("btn-cancel");
        let text = |s: &egui::epaint::ClippedShape| if let egui::Shape::Text(t) = &s.shape { Some((t.galley.text().to_string(), t.visual_bounding_rect())) } else { None };
        let shapes = w.shapes();
        let texts: Vec<_> = shapes.iter().filter_map(text).collect();
        assert!(texts.iter().any(|t| t.0 == i18n::tr("saving-title")));
        let button = texts.iter().find(|t| t.0 == cancel).expect("«Скасувати»").1.center();
        if by_click {
            w.press(egui::PointerButton::Primary, button, button);
        } else {
            w.key(egui::Key::Escape);
        }
        w.idle(2);
        assert_eq!(over.get(), Some(false), "by a click {by_click}");
        assert!(w.app.setfile.saving.is_none() && !w.app.slots.modal_up && w.app.dlg.alerts.is_empty());
        drop(held);
    }
}

/// The language-template command in a test, as a test once ran it: the template lands in the test process's own
/// settings folder (never the user's), and the folder is only recorded as opened (no file manager on the screen).
/// The same for an address egui itself was asked to open in a frame.
#[test]
fn the_template_command_in_a_test_touches_neither_the_user_folder_nor_the_screen() {
    /// Removes the test process's settings folder when the test ends, a panic included (only this test writes there).
    struct RemoveBase;
    impl Drop for RemoveBase {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(instance::test_base());
        }
    }
    let _g = i18n::isolate();
    let _clean = RemoveBase;
    shell::clear();
    let mut w = Win::new();
    w.app.dispatch(app::Command::LangTemplate);
    w.idle(3);
    let base = instance::test_base();
    let langs = instance::default_dir().expect("the settings folder").join("languages");
    assert!(langs.starts_with(&base), "the test's own folder: {}", langs.display());
    assert!(langs.join("template").join("en.ftl").is_file(), "the template written there");
    assert_eq!(shell::opened(), [langs.display().to_string()], "the folder only recorded");
    assert!(w.app.open_folder.is_none());
    // egui's own `open_url` is moved to the record at the end of the frame, not handed to the platform.
    let ctx = w.ctx.clone();
    let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1320.0, 860.0))), ..Default::default() };
    let out = ctx.run(raw, |ctx| {
        // The forbidden call on purpose: what the end of the frame does with it is the point.
        #[allow(clippy::disallowed_methods)]
        ctx.open_url(egui::OpenUrl::new_tab("https://example.org/"));
        w.app.frame_ui(ctx);
    });
    assert_eq!(shell::opened().last().map(String::as_str), Some("https://example.org/"));
    assert!(out.platform_output.open_url.is_none(), "nothing for the platform to open");
    shell::clear();
}

/// Insert's copy / paste kept for a text edit are the edit's own: the
/// frame's channel copy and paste ignore them (#26, review).
#[test]
fn inserts_events_kept_for_an_edit_are_not_the_frames() {
    let mut w = Win::new();
    w.app.active_doc_mut().unwrap().selection.insert(app::ChanKey::Analog(0));
    w.ctx.data_mut(|d| d.insert_temp(egui::Id::new(winkeys::KEPT_FOR_EDIT), (1u8, 0u8)));
    w.run(vec![egui::Event::Copy]);
    assert!(!w.app.clip.available(), "Ctrl+Insert in an edit copies no channel");
    w.run(vec![egui::Event::Copy]);
    assert!(w.app.clip.available(), "a plain copy still does");
}

/// A slid-out auto-hidden pane is a child of the frame, which a modal
/// dialog disables, and the dialog lies above it: the pane takes no
/// input under the dialog (its caption «×», its pin, the divider) and
/// does not cover it (final review, Important 1; #113).
#[test]
fn a_slid_out_pane_takes_no_input_while_a_dialog_is_up() {
    use app::CopyFocus;
    use docking::{Edge, Spot};
    use egui::PointerButton::Primary;
    let mut w = Win::new();
    w.app.dock.docks[PaneId::VECTOR].spot = Spot::Edge { edge: Edge::Right, outer: true };
    w.app.dock.docks[PaneId::VECTOR].pin();
    w.idle(3);
    w.run(vec![egui::Event::PointerMoved(w.app.geo.strip_hits[PaneId::VECTOR].buttons[0].center())]);
    w.idle(30);
    let canvas = w.app.geo.pane_canvas.iter().find(|(p, _)| *p == PaneId::VECTOR).map(|(_, r)| *r).expect("the slid-out diagram");
    // A press in its diagram: it holds the focus, so it stays out.
    w.press(Primary, canvas.center(), canvas.center());
    assert_eq!(w.app.chrome.copy_focus, CopyFocus::Diagram(PaneId::VECTOR));
    let away = w.app.geo.view_rects.expect("the view").0.left_top() + Vec2::new(40.0, 40.0);
    w.run(vec![egui::Event::PointerMoved(away)]);
    w.idle(5);
    w.app.slots.color_dialog = Some(egui::Color32::RED);
    w.idle(3);
    assert!(w.app.slots.modal_up);
    assert!(w.app.dock.docks[PaneId::VECTOR].out, "the pane is still out under the dialog");
    let area = w.app.geo.dock_areas.at(PaneId::VECTOR).expect("slid out");
    let close = Pos2::new(area.right() - dpi::s(11.0), area.top() + dpi::s(10.0));
    let dialog = w.ctx.memory(|m| m.area_rect(egui::Id::new(crate::i18n::tr("color-title")))).expect("the colour dialog");
    // Wherever the dialog lies, it is the window on top there.
    for at in [dialog.center(), Pos2::new(dialog.right() - 3.0, dialog.top() + 3.0)] {
        let layer = w.ctx.layer_id_at(at).expect("a layer");
        assert!(!crate::views::is_slid_pane_layer(layer, &w.app.pane_keys()), "{at:?}: the dialog is above the slid-out pane");
    }
    w.press(Primary, close, close);
    assert!(w.app.panes.visible(PaneId::VECTOR), "a press on the pane's caption button does nothing");
    let top = w.ctx.memory(|m| m.areas().top_layer_id(egui::Order::Middle));
    assert_eq!(top.map(|l| l.id), Some(egui::Id::new(crate::i18n::tr("color-title"))), "the dialog stays on top");
    // Its divider takes no drag either.
    // A point of it clear of the dialog (the dialog lies over its middle).
    let strip = w.app.geo.dock_dividers.at(PaneId::VECTOR).expect("its divider");
    let div = [strip.top() + 30.0, strip.bottom() - 30.0].into_iter().map(|y| Pos2::new(strip.center().x, y)).find(|p| !dialog.contains(*p)).expect("a divider point clear of the dialog");
    let extent = w.app.dock.docks[PaneId::VECTOR].slide_extent;
    let ev = |at, pressed| event::primary(at, pressed);
    w.run(vec![egui::Event::PointerMoved(div)]);
    w.run(vec![ev(div, true)]);
    w.run(vec![egui::Event::PointerMoved(div - Vec2::new(60.0, 0.0))]);
    w.run(vec![egui::Event::PointerMoved(div - Vec2::new(120.0, 0.0))]);
    w.idle(2);
    w.run(vec![ev(div - Vec2::new(120.0, 0.0), false)]);
    w.idle(3);
    assert_eq!(w.app.dock.docks[PaneId::VECTOR].slide_extent, extent, "a drag of the divider does nothing");
    // The dialog gone, the same press closes the pane.
    w.app.slots.color_dialog = None;
    w.idle(3);
    w.press(Primary, close, close);
    w.idle(30);
    assert!(!w.app.panes.visible(PaneId::VECTOR), "the dialog gone, the caption button works");
}

/// The frame disables its floating windows while a modal dialog is up
/// (the channel dialog open, the floating pane's mini-frame reads as
/// disabled): a press, a double-click or a drag on the floating pane's
/// caption, or a press on its tab, does nothing until the dialog is gone
/// (#113).
#[test]
fn a_floating_pane_takes_no_input_while_a_dialog_is_up() {
    use app::CopyFocus;
    use docking::Place;
    use egui::PointerButton::Primary;
    let mut w = Win::new();
    let docked = w.app.geo.dock_rects.at(PaneId::VECTOR).expect("the vector pane");
    let at = Pos2::new(docked.left() + 60.0, docked.top() + 10.0);
    let ev = |at, pressed| event::primary(at, pressed);
    w.run(vec![egui::Event::PointerMoved(at)]);
    w.run(vec![ev(at, true), ev(at, false)]);
    w.run(vec![ev(at, true), ev(at, false)]);
    w.idle(3);
    assert_eq!(w.app.dock.docks[PaneId::VECTOR].place, Place::Floating);
    let id = views::floating_pane_id(w.app.insts[PaneId::VECTOR].uid);
    let win = |w: &Win| w.ctx.memory(|m| m.area_rect(id)).expect("the floating window");
    let (caption, tab) = (Pos2::new(win(&w).left() + 60.0, win(&w).top() + 10.0), w.app.geo.pane_tab_rects.iter().find(|(p, _)| *p == PaneId::CIRCLE).map(|(_, r)| r.center()).expect("the circle tab"));
    let shown = win(&w);
    w.app.chrome.copy_focus = CopyFocus::View;
    w.app.slots.color_dialog = Some(egui::Color32::RED);
    w.idle(3);
    assert!(w.app.slots.modal_up);
    let dialog = w.ctx.memory(|m| m.area_rect(egui::Id::new(crate::i18n::tr("color-title")))).expect("the colour dialog");
    assert!(!dialog.contains(caption) && !dialog.contains(tab), "the dialog stays clear of the window's caption and tab");
    let (rect, front) = (win(&w), w.app.panes.front(w.app.dock.docks.members(PaneId::VECTOR)));
    w.press(Primary, caption, caption);
    assert_eq!(w.app.chrome.copy_focus, CopyFocus::View, "the caption's press");
    w.press(Primary, tab, tab);
    assert_eq!(w.app.panes.front(w.app.dock.docks.members(PaneId::VECTOR)), front, "the tab's press");
    w.run(vec![egui::Event::PointerMoved(caption)]);
    w.run(vec![ev(caption, true), ev(caption, false)]);
    w.run(vec![ev(caption, true), ev(caption, false)]);
    w.idle(3);
    assert_eq!(w.app.dock.docks[PaneId::VECTOR].place, Place::Floating, "the double-click on the caption");
    w.press(Primary, caption, caption + Vec2::new(90.0, 70.0));
    assert_eq!(win(&w), rect, "a drag of the caption");
    // A press on it does not raise it over the dialog.
    let top = w.ctx.memory(|m| m.areas().top_layer_id(egui::Order::Middle));
    assert_eq!(top.map(|l| l.id), Some(egui::Id::new(crate::i18n::tr("color-title"))), "the dialog stays above the floating window");
    // The dialog gone, the same press is the pane's again.
    w.app.slots.color_dialog = None;
    w.idle(3);
    w.press(Primary, caption, caption);
    assert_eq!(w.app.chrome.copy_focus, CopyFocus::Pane(PaneId::VECTOR), "the dialog gone");
    assert_eq!(win(&w).size(), shown.size(), "the window keeps its size");
}
