//! Pictures for a person to look at, written only when their `FV_…` variable is set: `window_dump` renders the window.

use super::*;

/// The dumps' mix of name formats (#453): the demo's channels in turn plain, bold, italic, underlined, bold italic,
/// bold underlined, all three; the discrete ones bold and italic underlined; one name coloured; and two formula
/// lanes, Ua² (all ≥ 0: its zero line lies next to its lane's bottom border, for #454's darker border) and −Ub².
fn mixed_name_formats(app: &mut App) {
    let _ = app.append_computed(&[("Ua2".into(), "Ua*Ua".into()), ("Ub2".into(), "0-Ub*Ub".into())]);
    let st = |bold, italic, underline| app::NameStyle { bold, italic, underline };
    let mix = [st(false, false, false), st(true, false, false), st(false, true, false), st(false, false, true), st(true, true, false), st(true, false, true), st(true, true, true)];
    let Some(d) = app.active_doc_mut() else { return };
    for (i, c) in d.chans.iter_mut().enumerate() {
        c.name_style = mix[i % mix.len()];
    }
    if let Some(c) = d.chans.get_mut(1) {
        c.name_color = Some(egui::Color32::from_rgb(0xB0, 0x20, 0x20));
    }
    if let Some(c) = d.computed.get_mut(0) {
        c.name_style = st(true, false, true);
    }
    for k in 0..d.osc.digital.len() {
        d.dig_mut(k).name_style = if k % 2 == 0 { st(true, false, false) } else { st(false, true, true) };
    }
}

/// `FV_WINDOW_DUMP=<file.png> cargo test window_dump` renders the window
/// (demo document, a few recent files) after a click at
/// `FV_WINDOW_CLICK=x,y` (default: the «Файл ▾» menu button), the
/// pointer then resting at `FV_WINDOW_HOVER=x,y`.
#[test]
fn window_dump() {
    let Ok(path) = std::env::var("FV_WINDOW_DUMP") else { return };
    let pos = |var: &str| {
        let s = std::env::var(var).ok()?;
        let (x, y) = s.split_once(',')?;
        Some(Pos2::new(x.trim().parse().ok()?, y.trim().parse().ok()?))
    };
    // `FV_WINDOW_NATIVE=<scale>`: started on a monitor at that display
    // scale (1.25 for 125 %) — the chrome at its DPI, the size in device
    // pixels (below).
    let native = std::env::var("FV_WINDOW_NATIVE").ok().and_then(|s| s.parse::<f32>().ok());
    chrome_dpi(native);
    // `FV_WINDOW_LANG=<code>` (`uk`, `en`): the interface language of the dump.
    let _lang = i18n::isolate();
    if let Ok(code) = std::env::var("FV_WINDOW_LANG") {
        assert!(i18n::set_language(&code), "unknown language {code}");
    }
    let at = pos("FV_WINDOW_CLICK").unwrap_or(Pos2::new(48.0, 12.0));
    let hover = pos("FV_WINDOW_HOVER").unwrap_or(at);
    // `FV_WINDOW_STATE=<name>` dispatches commands first.
    use app::Command as C;
    let cmds = match std::env::var("FV_WINDOW_STATE").unwrap_or_default().as_str() {
        "analysis" => vec![C::QuickAnalysis],
        "circle" => vec![C::ActivatePane(PaneId::CIRCLE)],
        "circletable" | "circlelegend" => vec![C::ActivatePane(PaneId::CIRCLE)],
        "difftable" => vec![C::ActivatePane(PaneId::DIFFERENTIAL)],
        "diff" => vec![C::ActivatePane(PaneId::DIFFERENTIAL)],
        "preview" => vec![C::PrintPreview],
        "print" => vec![C::Print],
        "pagesetup" => vec![C::PageSetup],
        "settings" => vec![C::Settings],
        "channels" => vec![C::ChannelsDialog],
        "coef" => vec![C::Coefficients],
        "fileparams" => vec![C::FileParams],
        "hdrcomment" => vec![C::HdrComment],
        "explorer" => vec![C::ToggleExplorer],
        "vizirs" => vec![C::ToggleVizir(0), C::ToggleVizir(1), C::ToggleVizir(2)],
        // `copies`: two more vector diagrams and one more circle diagram (tabs beside the first ones);
        "copies" => vec![C::AddCopy(app::Pane::Vector), C::AddCopy(app::Pane::Vector), C::AddCopy(app::Pane::Circle)],
        // `statusfields`: every kind of status field (three vertical and two horizontal visors) and a second record
        // with a long name (a cut tab).
        "statusfields" => (0..5).map(C::ToggleVizir).collect(),
        _ => vec![],
    };
    // `FV_WINDOW_RECORD=<file.cfg>`: that record instead of the demo
    // (`none`: no document).
    let mut app = match std::env::var("FV_WINDOW_RECORD") {
        // `none`: the window with no document.
        Ok(rec) if rec == "none" => App::new(),
        Ok(rec) => {
            let mut app = App::new();
            app.load_comtrade_path(std::path::Path::new(&rec));
            while !app.loading.is_empty() {
                app.poll_loading();
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            for c in &cmds {
                app.dispatch(c.clone());
            }
            app
        }
        Err(_) => demo(&cmds),
    };
    // `FV_WINDOW_ZOOM=<percent>` (one of the drop-down's 75, 100, 125, 150, 175, 200): the channel-area scale.
    if let Some(p) = std::env::var("FV_WINDOW_ZOOM").ok().and_then(|s| s.parse::<u16>().ok()) {
        app.dispatch(app::Command::AreaScale(p));
    }
    // `markers`: a mix of the channel headers' markers on: -DC on the first channel, -1 on the second, all three on
    // the third, RMS on the fourth.
    if std::env::var("FV_WINDOW_STATE").is_ok_and(|s| s == "markers") {
        if let Some(d) = app.active_doc_mut() {
            let n = d.chans.len();
            for (i, (dc, inv, rms)) in [(true, false, false), (false, true, false), (true, true, true), (false, false, true)].into_iter().enumerate().filter(|(i, _)| *i < n) {
                d.chans[i].remove_dc = dc;
                d.chans[i].invert = inv;
                if rms {
                    d.chans[i].mode = app::ValueMode::Rms;
                }
            }
        }
    }
    // `FV_WINDOW_FORMATS=1`: the channels' names in a mix of formats (`mixed_name_formats`).
    if std::env::var_os("FV_WINDOW_FORMATS").is_some() {
        mixed_name_formats(&mut app);
    }
    // `FV_WINDOW_CHAN_FORMATTING=0`: the «Канали» dialog (`channels`) with its formatting columns hidden.
    if std::env::var("FV_WINDOW_CHAN_FORMATTING").is_ok_and(|s| s == "0") {
        if let Some(st) = app.dlg.channels.as_mut() {
            st.formatting = false;
        }
    }
    // `namesub`: the channel menu on three selected channels (two analog, one discrete) at (`FV_WINDOW_MENU=x,y`):
    // hover its «Назва» item (`FV_WINDOW_HOVER`) for the format toggles.
    if std::env::var("FV_WINDOW_STATE").is_ok_and(|s| s == "namesub") {
        let at = pos("FV_WINDOW_MENU").unwrap_or(Pos2::new(300.0, 300.0));
        if let Some(d) = app.active_doc_mut() {
            d.selection = [app::ChanKey::Analog(0), app::ChanKey::Analog(1), app::ChanKey::Digital(0)].into_iter().collect();
            d.chans[0].name_style.bold = true;
            d.chans[1].name_style.bold = true;
            d.dig_mut(0).name_style = app::NameStyle { bold: true, italic: false, underline: true };
        }
        let doc = app.active_doc().map_or(0, |d| d.serial);
        app.lane_menu_serial += 1;
        app.lane_menu = Some(lanes::LaneMenu { serial: app.lane_menu_serial, doc, pos: at, kind: lanes::LaneMenuKind::Channels });
    }
    // `colordlg`: the colour dialog on the first channel's colour.
    if std::env::var("FV_WINDOW_STATE").is_ok_and(|s| s == "colordlg") {
        app.slots.color_dialog = app.active_doc().and_then(|d| crate::chandlg::rows(d).into_iter().next().map(|k| d.color_of(k)));
    }
    // `chansub`: a second vector diagram and the channel menu opened on the first channel at
    // (`FV_WINDOW_MENU=x,y`): hover its «Відображати на векторній діаграмі» item (`FV_WINDOW_HOVER`) for the list.
    // `chansubrenum`: the same after a renumber (#426) — three vector diagrams, №1 closed: the former №2 and №3
    // are №1 and №2. `renum`: that without the menu.
    let renum = std::env::var("FV_WINDOW_STATE").is_ok_and(|s| s == "chansubrenum");
    if renum || std::env::var("FV_WINDOW_STATE").is_ok_and(|s| s == "renum") {
        app.dispatch(C::AddCopy(app::Pane::Vector));
        app.dispatch(C::AddCopy(app::Pane::Vector));
        app.remove_diagram(app::PaneId::VECTOR);
    }
    if std::env::var("FV_WINDOW_STATE").is_ok_and(|s| s == "chansub") || renum {
        if !renum {
            app.dispatch(C::AddCopy(app::Pane::Vector));
        }
        let at = pos("FV_WINDOW_MENU").unwrap_or(Pos2::new(300.0, 300.0));
        if let Some(d) = app.active_doc_mut() {
            d.selection.clear();
            d.selection.insert(app::ChanKey::Analog(0));
            d.chans[0].on_vector = true;
        }
        let doc = app.active_doc().map_or(0, |d| d.serial);
        app.lane_menu_serial += 1;
        app.lane_menu = Some(lanes::LaneMenu { serial: app.lane_menu_serial, doc, pos: at, kind: lanes::LaneMenuKind::Channels });
    }
    // `autohidecopies`: five more vector diagrams (`FV_WINDOW_COPIES`), the group auto-hidden at the left edge or
    // `FV_WINDOW_EDGE=left|right|top|bottom` (its strip's buttons).
    if std::env::var("FV_WINDOW_STATE").is_ok_and(|s| s == "autohidecopies") {
        let copies = std::env::var("FV_WINDOW_COPIES").ok().and_then(|v| v.parse().ok()).unwrap_or(5);
        for _ in 0..copies {
            app.dispatch(C::AddCopy(app::Pane::Vector));
        }
        let host = app.dock.docks.host(PaneId::VECTOR);
        app.dock.docks.leave(host, |_| true);
        let edge = match std::env::var("FV_WINDOW_EDGE").unwrap_or_default().as_str() {
            "left" => Some(docking::Edge::Left),
            "right" => Some(docking::Edge::Right),
            "top" => Some(docking::Edge::Top),
            "bottom" => Some(docking::Edge::Bottom),
            _ => None,
        };
        if let Some(edge) = edge {
            app.dock.docks[host].spot = docking::Spot::Edge { edge, outer: true };
        }
        app.dock.docks[host].pin();
    }
    // `pairdlg`: the differential diagram's «Канали ▸ Створити» (the pair dialog).
    if std::env::var("FV_WINDOW_STATE").is_ok_and(|s| s == "pairdlg") {
        app.diag_cmd(crate::app::PaneId::DIFFERENTIAL, diagram::DiagCmd::CreatePairs);
    }
    // `addformula`: «Швидкий аналіз» with «Додати нову формулу» over it.
    if std::env::var("FV_WINDOW_STATE").is_ok_and(|s| s == "addformula") {
        app.dispatch(C::QuickAnalysis);
        app.open_formula_dlg();
        // `FV_ADDFORMULA_FORM=<dialog>`: the first tree item hosting it.
        if let Some(d) = std::env::var("FV_ADDFORMULA_FORM").ok().and_then(|v| v.parse::<u16>().ok()) {
            fn find(nodes: &[fvb_core::addformula::Node], path: &mut Vec<&'static str>, d: u16) -> Option<Vec<&'static str>> {
                for n in nodes {
                    match *n {
                        fvb_core::addformula::Node::Leaf(l, f) if f == d => {
                            let mut p = path.clone();
                            p.push(l);
                            return Some(p);
                        }
                        fvb_core::addformula::Node::Group(l, k) => {
                            path.push(l);
                            let r = find(k, path, d);
                            path.pop();
                            if r.is_some() {
                                return r;
                            }
                        }
                        _ => {}
                    }
                }
                None
            }
            if let (Some(path), Some(st)) = (find(fvb_core::addformula::TREE, &mut Vec::new(), d), app.slots.formula_dlg.as_mut()) {
                st.select(path, Some(d));
            }
        }
    }
    // `ratealert`: «Параметри осцилограми» with a refused rate's box over it.
    if std::env::var("FV_WINDOW_STATE").is_ok_and(|s| s == "ratealert") {
        app.dispatch(C::FileParams);
        app.dlg.push_alert(i18n::tr("diag-error-int"));
    }
    // `FV_WINDOW_STATE=windows`: «Вікна» over two documents; `twodocs`:
    // the two documents alone (the tabs' ▾ list).
    if std::env::var("FV_WINDOW_STATE").is_ok_and(|s| s == "windows" || s == "twodocs" || s == "statusfields") {
        let osc = fvb_core::comtrade::parse(app::DEMO_CFG, app::DEMO_DAT).unwrap();
        let name = if std::env::var("FV_WINDOW_STATE").is_ok_and(|s| s == "statusfields") { "a_record_with_a_very_long_name_2026-12-09.cfg" } else { "Підстанція 2" };
        app.add_doc(app::Doc::new(osc, name.into()));
        if name.starts_with("a_record") {
            app.active = Some(0);
        }
        if std::env::var("FV_WINDOW_STATE").is_ok_and(|s| s == "windows") {
            app.open_windows_dialog();
        }
    }
    // `FV_WINDOW_STATE=tabs`: the four records of the drawing of the tabs (#647), the first with unsaved changes; with
    // `FV_WINDOW_TABS=n` as many as that, the further ones with long names; the active one is `FV_WINDOW_ACTIVE` (0);
    // `FV_WINDOW_GROUPS=1`: the third and the further ones in a second tab group.
    let tabs = std::env::var("FV_WINDOW_STATE").is_ok_and(|s| s == "tabs");
    let number = |var: &str| std::env::var(var).ok().and_then(|v| v.parse::<usize>().ok());
    if tabs {
        const NAMES: [&str; 4] = ["demo_fault.cfg", "ПС-1 02.03.cfg", "ДЗ Л-3 пуск.cff", "Т-1 диф.cfg"];
        app.docs.clear();
        for k in 0..number("FV_WINDOW_TABS").unwrap_or(NAMES.len()) {
            let osc = fvb_core::comtrade::parse(app::DEMO_CFG, app::DEMO_DAT).unwrap();
            let name = NAMES.get(k).map_or_else(|| format!("Підстанція 110 кВ Л-{k} 2026-12-{:02} пуск захисту.cfg", k + 1), |n| (*n).into());
            app.add_doc(app::Doc::new(osc, name));
        }
        app.active = Some(number("FV_WINDOW_ACTIVE").unwrap_or(0));
        // The oscillogram alone, as in the drawing; `FV_WINDOW_PANES=1`: the diagrams too.
        for p in [app::Pane::Circle, app::Pane::Differential, app::Pane::Vector, app::Pane::Frequency] {
            if number("FV_WINDOW_PANES").is_none() && app.pane_checked(p) {
                app.dispatch(C::TogglePane(p));
            }
        }
    }
    // `FV_WINDOW_STATE=about`: «Про програму».
    if std::env::var("FV_WINDOW_STATE").is_ok_and(|s| s == "about") {
        app.slots.show_about = true;
    }
    // `FV_WINDOW_STATE=alert`: the different-units message over the window.
    if std::env::var("FV_WINDOW_STATE").is_ok_and(|s| s == "alert") {
        app.dlg.push_alert(i18n::tr(lanes::MSG_COMBINE_UNITS));
    }
    // `FV_WINDOW_STATE=comments`: a moment, a level line and an area —
    // and a level on the first digital lane (as a `.set` may hold).
    // `hdrcomment`: the demo record has no path, which the dialog needs (`.cfg` / `.cff`).
    if std::env::var("FV_WINDOW_STATE").is_ok_and(|s| s == "hdrcomment") {
        if let Some(d) = app.active_doc_mut() {
            d.path = Some("/x/rec.cfg".into());
        }
        app.dispatch(app::Command::HdrComment);
        if let Some(e) = app.dlg.hdr_edit.as_mut() {
            e.text = "Перший рядок
другий рядок".into();
        }
    }
    // `commentdlg`: the same, with the first element's text dialog open.
    if std::env::var("FV_WINDOW_STATE").is_ok_and(|s| s == "comments" || s == "commentdlg") {
        use comments::{Comment, CommentKind};
        use app::ChanKey;
        if let Some(d) = app.active_doc_mut() {
            let mut m = Comment::new(CommentKind::Moment { pos: 60 });
            m.text = "Пуск".into();
            d.comments.push(m);
            d.comments.push(Comment::new(CommentKind::Level { chan: ChanKey::Analog(0), value: 0.0, from: 20, to: 50 }));
            d.comments.push(Comment::new(CommentKind::Area { chan_from: ChanKey::Analog(1), chan_to: ChanKey::Analog(2), from: 100, to: 160 }));
            d.comments.push(Comment::new(CommentKind::Level { chan: ChanKey::Digital(0), value: 0.3, from: 20, to: 120 }));
        }
        if std::env::var("FV_WINDOW_STATE").is_ok_and(|s| s == "commentdlg") {
            app.slots.comment_edit = Some(comments::CommentEdit { idx: 0, text: "Пуск
другий рядок".into() });
        }
    }
    // `FV_WINDOW_STATE=unlikefile`: the save's question about channels the record's file does not have (#574).
    if std::env::var("FV_WINDOW_STATE").is_ok_and(|s| s == "unlikefile") {
        if let Some(d) = app.active_doc_mut() {
            d.path = Some("/x/rec_7316.cfg".into());
            d.selection = [app::ChanKey::Analog(0)].into();
        }
        app.copy_channels_for_merge();
        app.paste_channels_for_merge();
        app.dispatch(app::Command::Save);
    }
    // `FV_WINDOW_STATE=complexchannels`: the window of a Save As, with vector channels (#574, #624).
    if std::env::var("FV_WINDOW_STATE").is_ok_and(|s| s == "complexchannels") {
        // `FV_WINDOW_PLAIN=1`: no such channels.
        let names: &[&str] = if std::env::var_os("FV_WINDOW_PLAIN").is_some() { &[] } else { &["Zab", "Zbc", "Zca"] };
        app.append_computed(&names.iter().map(|n| (n.to_string(), format!("Ua/{}[Ohm]", if *n == "Zca" { "Ib" } else { "Ia" }))).collect::<Vec<_>>());
        // `FV_WINDOW_LOST=1`: with one whose formula is gone.
        if std::env::var_os("FV_WINDOW_LOST").is_some() {
            app.delete_channels(0, &[app::ChanKey::Analog(4)], false);
        }
        app.ask_save_as(0, |_, _, _| {});
        // `FV_WINDOW_SAVE=1991 BINARY`: the standard and the data format chosen in it; `two`: two channels, `cff`.
        let chosen = std::env::var("FV_WINDOW_SAVE").unwrap_or_default();
        if let Some(w) = &mut app.setfile.window {
            for word in chosen.split_whitespace() {
                match word {
                    "two" => w.how.complex = crate::setfile::ComplexAs::Two,
                    "cff" => w.cff = true,
                    _ => match word.parse() {
                        Ok(rev) => w.choose_rev(rev),
                        Err(_) => w.how.file.data = fvb_core::comtrade::FileType::DATA.into_iter().find(|d| d.name() == word).unwrap(),
                    },
                }
            }
        }
        app.note_save_choice();
    }
    // `deletebox`: the question about the channels computed from those to be deleted (#584).
    if std::env::var("FV_WINDOW_STATE").is_ok_and(|s| s == "deletebox") {
        app.append_computed(&[("Uab".into(), "Ua-Ub".into()), ("Uca".into(), "Uc-Ua".into()), ("P".into(), "Ua*Ia [W]".into())]);
        app.ask_delete(0, &[app::ChanKey::Analog(0), app::ChanKey::Analog(1)]);
    }
    // `FV_WINDOW_STATE=analysis`: two formula channels in the list.
    if std::env::var("FV_WINDOW_STATE").is_ok_and(|s| s == "analysis") && std::env::var("FV_WINDOW_RECORD").is_err() {
        app.append_computed(&[("Uab".into(), "Ua-Ub".into()), ("P".into(), "Ua*Ia [W]".into())]);
        app.dispatch(app::Command::QuickAnalysis);
        app.formula_page.selected = Some(1);
        // `FV_ANALYSIS_TAB=sym|zero|phph|phase|diff`: that page of the sheet instead of the formula editor.
        let tab = match std::env::var("FV_ANALYSIS_TAB").unwrap_or_default().as_str() {
            "sym" => Some(app::AnalysisTab::Symmetric),
            "zero" => Some(app::AnalysisTab::Zero),
            "phph" => Some(app::AnalysisTab::PhasePhase),
            "phase" => Some(app::AnalysisTab::Phase),
            "diff" => Some(app::AnalysisTab::Differential),
            _ => None,
        };
        if let Some(tab) = tab {
            app.analysis_tab = tab;
            app.quick_show_page();
        }
    }
    // `FV_WINDOW_STATE=vecvalues`: the vector diagram's values table.
    // `FV_WINDOW_STATE=floating`: the diagram tab group in its own
    // window; `autohide`: pinned to the right strip and slid out;
    // `dockleft` / `dockbottom` / `docktab` / `dockmarkers` below.
    match std::env::var("FV_WINDOW_STATE").unwrap_or_default().as_str() {
        "floating" => {
            app.dock.docks.leave(PaneId::VECTOR, |_| true);
            app.dock.docks[PaneId::VECTOR].double_click(egui::pos2(60.0, 220.0));
        }
        // `groups`: the record open twice, the second copy's tab let go
        // over the view (a second, vertical tab group — at pass 2,
        // once the area is laid out).
        "groups" => {
            if let Some(path) = app.docs.first_mut().and_then(|d| d.path.take()) {
                app.load_comtrade_path(&path);
                while !app.loading.is_empty() {
                    app.poll_loading();
                    std::thread::sleep(std::time::Duration::from_millis(5));
                }
                app.docs[0].path = Some(path);
            }
        }
        "autohide" => {
            app.dock.docks.leave(PaneId::VECTOR, |_| true);
            let d = &mut app.dock.docks[PaneId::VECTOR];
            d.pin();
            (d.out, d.slide) = (true, 1.0);
        }
        // Smart-docking arrangements: the group on the left
        // edge; the frequency diagram on the frame's bottom edge; the frequency one tabbed
        // into the group (in front); the frequency one dragged over the group
        // (the markers, the hot centre's preview — hover the pane);
        // the differential diagram on its own beside the group (`docksplit`).
        "dockleft" => app.dock.docks[PaneId::VECTOR].spot = docking::Spot::Edge { edge: docking::Edge::Left, outer: true },
        "dockbottom" => app.dock.docks.drop_on(PaneId::FREQUENCY, docking::Drop::Edge(docking::Edge::Bottom, true), None, 200.0),
        "docktab" => {
            app.dock.docks[PaneId::FREQUENCY].spot = docking::Spot::Tab(PaneId::VECTOR);
            app.dispatch(app::Command::ActivatePane(app::PaneId::FREQUENCY));
        }
        // An `.osc`-like trigger at sample 60 (the dotted line, the
        // ruler from it).
        "trigger" => {
            if let Some(d) = app.active_doc_mut() {
                d.osc.trigger_sample = 60;
            }
        }
        "docksplit" => app.dock.docks[PaneId::DIFFERENTIAL].spot = docking::Spot::Beside(PaneId::VECTOR, docking::Edge::Left),
        "dockmarkers" => {
            app.dock.docks[PaneId::FREQUENCY].double_click(egui::pos2(80.0, 300.0));
            app.dock.drag = Some((PaneId::FREQUENCY, egui::vec2(40.0, 10.0)));
            app.dock.drag_hold = true;
        }
        _ => {}
    }
    // `FV_WINDOW_STATE=keytips` / `keytipsmenu`: the tab-level keytips,
    // or the application menu opened by «F».
    // (Sent as keys after the click passes; a click ends keytip mode.)
    let kt_state = std::env::var("FV_WINDOW_STATE").unwrap_or_default();
    // `FV_WINDOW_STATE=difftable`: a differential pair (Iдиф the first
    // channel, Iгальм the second) and its values table.
    if std::env::var("FV_WINDOW_STATE").is_ok_and(|s| s == "difftable") {
        app.track_settings();
        app.insts[PaneId::DIFFERENTIAL].opts.diff_values = true;
        if let Some(d) = app.active_doc_mut() {
            let (a, b) = (d.osc.analog[0].id.clone(), d.osc.analog[1].id.clone());
            d.dif_pairs.push(diagram::ChanPair::new(a, b));
            d.main_cursor = 300;
        }
    }
    // `FV_WINDOW_STATE=circletable`: the first channel and an R/X pair
    // of the first two on the circle diagram, the values table (mode 2);
    // `circlelegend`: the same with the legend instead.
    let circle_state = std::env::var("FV_WINDOW_STATE").unwrap_or_default();
    if circle_state == "circletable" || circle_state == "circlelegend" {
        app.track_settings();
        app.insts[PaneId::CIRCLE].opts.circle_readout = if circle_state == "circletable" { 2 } else { 0 };
        if let Some(d) = app.active_doc_mut() {
            d.chans[0].on_circle = true;
            let (a, b) = (d.osc.analog[0].id.clone(), d.osc.analog[1].id.clone());
            d.rx_pairs.push(diagram::ChanPair::new(a, b));
        }
    }
    if std::env::var("FV_WINDOW_STATE").is_ok_and(|s| s == "vecvalues") {
        app.track_settings();
        app.insts[PaneId::VECTOR].opts.vec_show_values = true;
    }
    // `FV_WINDOW_STATE=paste`: the first analog and digital channels
    // copied and pasted back, 3 ms later (pending, bit 14).
    // `FV_WINDOW_STATE=lanemenu`: the channel context menu at (120, 230), on the first analog channel; `lanemenulist`: with
    // three vector diagrams; `lanemenuboth`: on three channels in different states; `lanemenudiscrete`: on a discrete one;
    // `lanerename`: the field of the second channel of a combined lane.
    let menu_state = std::env::var("FV_WINDOW_STATE").unwrap_or_default();
    if menu_state.starts_with("lane") {
        use app::ChanKey;
        if menu_state == "lanemenulist" {
            app.add_copy(app::Pane::Vector);
            let last = app.add_copy(app::Pane::Vector);
            app.active_doc_mut().unwrap().selection = [ChanKey::Analog(0)].into();
            app.toggle_copy_flag(0, last);
        }
        let d = app.active_doc_mut().unwrap();
        (d.chans[0].on_freq, d.chans[0].on_vector) = (true, true);
        d.selection = match menu_state.as_str() {
            "lanemenudiscrete" => [ChanKey::Digital(0)].into(),
            "lanemenuboth" => [ChanKey::Analog(0), ChanKey::Analog(1), ChanKey::Analog(2)].into(),
            _ => [ChanKey::Analog(0)].into(),
        };
        (d.chans[1].mode, d.chans[2].invert, d.chans[1].name_style.bold) = (app::ValueMode::Rms, true, true);
        if menu_state == "lanerename" {
            d.selection = [ChanKey::Analog(0), ChanKey::Analog(1)].into();
            assert!(d.combine_selected());
            app.open_rename(0, ChanKey::Analog(1));
        }
    }
    if menu_state.starts_with("lanemenu") {
        app.lane_menu_serial += 1;
        app.lane_menu = Some(lanes::LaneMenu { serial: app.lane_menu_serial, doc: app.active_doc().unwrap().serial, pos: Pos2::new(120.0, 230.0), kind: lanes::LaneMenuKind::Channels });
    }
    if std::env::var("FV_WINDOW_STATE").is_ok_and(|s| s == "paste") {
        use app::ChanKey;
        if let Some(d) = app.active_doc_mut() {
            d.selection.extend([ChanKey::Analog(0), ChanKey::Digital(0)]);
        }
        app.dispatch(app::Command::Copy);
        app.dispatch(app::Command::Paste);
        if let Some(d) = app.active_doc_mut() {
            d.set_merge_offset(0.003);
        }
    }
    // `FV_WINDOW_STATE=group`: the first three channels grouped, the
    // second with Max/Min too.
    if std::env::var("FV_WINDOW_STATE").is_ok_and(|s| s == "group") {
        if let Some(d) = app.active_doc_mut() {
            for c in d.chans.iter_mut().take(3) {
                c.group = Some(1);
            }
            if let Some(c) = d.chans.get_mut(1) {
                c.stats.minmax = true;
            }
        }
    }
    // `limits`: display limits (#533) on the first lane, on the next two combined, on the fourth with every marker on
    // (too long for its room), on a formula lane; `limitsmenu`: the channel menu on the first one at
    // (`FV_WINDOW_MENU=x,y`); `limitsone` / `limitstwo`: the window for the
    // voltages, and for the voltages and currents.
    let limits = std::env::var("FV_WINDOW_STATE").unwrap_or_default();
    if limits.starts_with("limits") {
        use app::ChanKey;
        let _ = app.append_computed(&[("Ua2".into(), "Ua*2 [V]".into())]);
        if let Some(d) = app.active_doc_mut() {
            d.set_shown_window(ChanKey::Analog(0), -20.0, 60.0);
            d.selection = [ChanKey::Analog(1), ChanKey::Analog(2)].into();
            assert!(d.combine_selected());
            for k in [1, 2] {
                d.set_shown_window(ChanKey::Analog(k), -60.0, 90.0);
            }
            (d.chans[3].remove_dc, d.chans[3].invert, d.chans[3].mode) = (true, true, app::ValueMode::Rms);
            d.recompute_signals();
            d.set_shown_window(ChanKey::Analog(3), 0.123456, 12_345.6);
            d.set_shown_window(ChanKey::Computed(0), -120.0, 75_000.0);
            d.selection = match limits.as_str() {
                "limitsone" => (0..3).map(ChanKey::Analog).collect(),
                "limitstwo" => (0..6).map(ChanKey::Analog).collect(),
                _ => [ChanKey::Analog(0)].into(),
            };
        }
        if limits == "limitsmenu" {
            let at = pos("FV_WINDOW_MENU").unwrap_or(Pos2::new(300.0, 200.0));
            app.lane_menu_serial += 1;
            app.lane_menu = Some(lanes::LaneMenu { serial: app.lane_menu_serial, doc: app.active_doc().unwrap().serial, pos: at, kind: lanes::LaneMenuKind::Channels });
        } else if limits != "limits" {
            app.dlg.limits = app.active_doc().and_then(limits_dlg::LimitsDlg::of);
        }
    }
    // `axis`: added time axes below the second analog lane (from the record's start) and among the discrete rows (from
    // visor 1, on sample 40), with `FV_WINDOW_AXIS_ZERO=0..4` the zero of the first one (`AxisZero::code`), the trigger 25.5 ms
    // after the start; `axismenu`: the first one's menu at (`FV_WINDOW_MENU=x,y`); `axisrename`: its rename dialog;
    // `axispage`: the page that adds one; `axischannels`: the «Канали» window.
    if let Some(axis) = std::env::var("FV_WINDOW_STATE").ok().filter(|s| s.starts_with("axis")) {
        use crate::app::{ChanKey, TimeUnit};
        use crate::timeaxis::AxisZero;
        let zero = std::env::var("FV_WINDOW_AXIS_ZERO").ok().and_then(|v| v.parse().ok()).and_then(AxisZero::of_code).unwrap_or(AxisZero::Start);
        if let Some(d) = app.active_doc_mut() {
            while d.osc.digital.len() < 3 {
                let mut c = d.osc.digital[0].clone();
                c.id = format!("Дискретний {}", d.osc.digital.len() + 1);
                d.osc.digital.push(c);
                d.digital_visible.push(true);
            }
            let start = "10:00:00.000000";
            (d.osc.stamps.start_date, d.osc.stamps.trigger_date) = ("01/02/2026".into(), "01/02/2026".into());
            (d.osc.stamps.start_time, d.osc.stamps.trigger_time) = (start.into(), "10:00:00.025500".into());
            for i in 2..d.chans.len() {
                d.chans[i].visible = false;
            }
            (d.main_cursor, d.aux_cursor, d.v3_cursor, d.v_shown) = (40, 60, 90, [true, true, true]);
            d.selection = [ChanKey::Analog(1)].into();
            d.add_axis(&i18n::tr("axis-default-name"), TimeUnit::Milli, zero, true);
            d.selection = [ChanKey::Digital(0)].into();
            d.add_axis("Від візира 1", TimeUnit::Micro, AxisZero::Visor(0), true);
        }
        // The oscillogram alone, wide enough for a few values.
        for p in [app::Pane::Circle, app::Pane::Differential, app::Pane::Vector, app::Pane::Frequency] {
            if app.pane_checked(p) {
                app.dispatch(C::TogglePane(p));
            }
        }
        let (doc, id) = app.active_doc().map(|d| (d.serial, d.axes[0].id)).unwrap();
        match axis.as_str() {
            "axismenu" => {
                let at = pos("FV_WINDOW_MENU").unwrap_or(Pos2::new(300.0, 200.0));
                app.lane_menu_serial += 1;
                app.lane_menu = Some(lanes::LaneMenu { serial: app.lane_menu_serial, doc, pos: at, kind: lanes::LaneMenuKind::Axis(id) });
            }
            "axischannels" => app.dispatch(C::ChannelsDialog),
            "axisrename" => app.dlg.axis_name = Some(crate::axis_page::AxisNameDlg { doc, id, text: i18n::tr("axis-default-name"), fresh: true }),
            "axispage" => {
                app.dispatch(C::QuickAnalysis);
                app.analysis_tab = app::AnalysisTab::TimeAxis;
                app.axis_page.focus = true;
            }
            _ => {}
        }
    }
    // `rows`: the oscillogram alone with analog lanes, a formula one, an added time axis and three discrete rows, to drag
    // them by their names (`FV_WINDOW_DRAG`).
    if std::env::var("FV_WINDOW_STATE").is_ok_and(|s| s == "rows") {
        let _ = app.append_computed(&[("Uab".into(), "Ua-Ub".into())]);
        if let Some(d) = app.active_doc_mut() {
            while d.osc.digital.len() < 3 {
                let n = d.osc.digital.len();
                let mut c = d.osc.digital[0].clone();
                c.samples.rotate_right(n * 23);
                c.id = format!("Дискретний {}", n + 1);
                d.osc.digital.push(c);
                d.digital_visible.push(true);
            }
            (2..d.chans.len()).filter(|&i| i != 3).for_each(|i| d.chans[i].visible = false);
            d.selection = [app::ChanKey::Digital(0)].into();
            d.add_axis(&i18n::tr("axis-default-name"), app::TimeUnit::Milli, crate::timeaxis::AxisZero::Start, true);
            d.selection.clear();
        }
        for p in [app::Pane::Circle, app::Pane::Differential, app::Pane::Vector, app::Pane::Frequency] {
            if app.pane_checked(p) {
                app.dispatch(C::TogglePane(p));
            }
        }
    }
    // `readme`: the picture of README.md (docs/screenshot.png), made with `FV_WINDOW_STATE=readme FV_WINDOW_LANG=en
    // FV_WINDOW_CLICK=1100,6` and packed with `magick a.png -strip b.png`: the demo record with two visors and an added time
    // axis from its trigger; docked beside it the vector diagram and the circle one, with the impedance of the faulted
    // phase and the characteristics.
    if std::env::var("FV_WINDOW_STATE").is_ok_and(|s| s == "readme") {
        app.append_computed(&[("3I0".into(), "3I0: (Ia, Ib, Ic)".into()), ("Za".into(), "Mod:(Zk: (Ua, Ia, \"3I0\", 0, 0.7, 0, 0, 0, 0.1))".into())]);
        app.track_settings();
        app.panes.set(PaneId::DIFFERENTIAL, false);
        app.panes.set(PaneId::FREQUENCY, false);
        app.dock.docks[PaneId::CIRCLE].spot = docking::Spot::Beside(PaneId::VECTOR, docking::Edge::Right);
        app.dock.docks[PaneId::VECTOR].extent = Some(790.0);
        let v = &mut app.insts[PaneId::CIRCLE].view;
        (v.z, v.oy) = (6.0, 3);
        app.plane_mut(PaneId::CIRCLE).block_idx = 1;
        app.ensure_block_state(PaneId::CIRCLE);
        app.insts[PaneId::VECTOR].opts.vec_angle_ref = Some("Ua".into());
        if let Some(d) = app.active_doc_mut() {
            d.chans.iter_mut().for_each(|c| c.on_vector = true);
            d.computed[0].visible = false;
            d.computed[1].on_circle = true;
            d.recompute_signals();
            (d.main_cursor, d.aux_cursor, d.v_shown, d.v1_placed) = (290, 100, [true, true, false], true);
            d.selection = [app::ChanKey::Analog(2)].into();
            d.add_axis(&i18n::tr("axis-default-name"), app::TimeUnit::Milli, crate::timeaxis::AxisZero::Trigger, true);
            d.selection.clear();
        }
    }
    // `FV_WINDOW_XSCALE=f`: the horizontal scale (`px_per_sample()·f` px per sample: 25·f at 100 %).
    if let Some(f) = std::env::var("FV_WINDOW_XSCALE").ok().and_then(|s| s.parse().ok()) {
        if let Some(d) = app.active_doc_mut() {
            d.xscale = Some(f);
        }
    }
    app.mru = vec!["/data/osc/2024-05-01 Підстанція 110 кВ.cfg".into(), "/data/osc/short.cff".into()];
    let size = pos("FV_WINDOW_SIZE").map_or(Vec2::new(1320.0, 860.0), |p| p.to_vec2());
    // `FV_WINDOW_BUTTON=right`: a right click (context menus).
    let button = if std::env::var("FV_WINDOW_BUTTON").is_ok_and(|b| b == "right") { egui::PointerButton::Secondary } else { egui::PointerButton::Primary };
    let ev = |pressed| event::button(at, button, pressed);
    let mut passes = vec![vec![], vec![], vec![egui::Event::PointerMoved(at), ev(true)], vec![ev(false)], vec![egui::Event::PointerMoved(hover)], vec![], vec![], vec![]];
    // `FV_WINDOW_DRAG=x,y`: the button pressed at `FV_WINDOW_CLICK` is held and the pointer moved there; with
    // `FV_WINDOW_DROP=1` it is let go there.
    if let Some(to) = pos("FV_WINDOW_DRAG") {
        passes.truncate(3);
        passes.extend((1..=10).map(|k| vec![egui::Event::PointerMoved(at + (to - at) * (k as f32 / 10.0))]));
        passes.extend([vec![], vec![]]);
        if std::env::var_os("FV_WINDOW_DROP").is_some() {
            passes.extend([vec![event::button(to, button, false)], vec![], vec![]]);
        }
    }
    let key = |key| vec![event::key(key)];
    if kt_state == "keytips" || kt_state == "keytipsmenu" {
        passes.push(key(egui::Key::F10));
        if kt_state == "keytipsmenu" {
            passes.push(key(egui::Key::F));
        }
        passes.extend([vec![], vec![], vec![]]);
    }
    // `FV_WINDOW_KEYTIPS=tabs|p`: F10 (then P) over any state — the
    // print preview's keytips with `FV_WINDOW_LATE=preview`.
    if let Ok(k) = std::env::var("FV_WINDOW_KEYTIPS") {
        passes.extend([vec![], vec![]]);
        passes.push(key(egui::Key::F10));
        if k == "p" {
            passes.push(key(egui::Key::P));
        }
        passes.extend([vec![], vec![], vec![]]);
    }
    // `FV_WINDOW_KEYS=n`: В1 put on the last whole visible sample, then n presses of → (each with a frame after it);
    // `FV_WINDOW_CLICK` should then point at a harmless place (say `1300,6`).
    let keys_n = std::env::var("FV_WINDOW_KEYS").ok().and_then(|v| v.parse::<usize>().ok());
    for _ in 0..keys_n.unwrap_or(0) {
        passes.push(key(egui::Key::ArrowRight));
        passes.push(vec![]);
    }
    let fonts = app_fonts();
    // `FV_WINDOW_BLOCK=<n|name>`: the active diagram grid's block (0 =
    // «Немає»; with `FV_WINDOW_STATE=diff` the differential one), set
    // after the first passes have bound the grid to the document.
    let block = std::env::var("FV_WINDOW_BLOCK").ok();
    // `FV_WINDOW_LATE=preview`: the preview opened once the view is laid out.
    let late_preview = std::env::var("FV_WINDOW_LATE").is_ok_and(|v| v == "preview");
    let mut pass = 0;
    let paint = |ctx: &egui::Context| {
        if pass == 7 && keys_n.is_some() {
            if let Some((full, plot)) = app.geo.view_rects {
                let left = app.geo.view_left;
                if let Some(d) = app.active_doc_mut() {
                    let visible = oscgeom::visible_count(plot.right() - full.left(), left, d.xscale.unwrap_or(1.0));
                    (d.main_cursor, d.v_shown[0], d.v1_placed) = (d.first + visible, true, true);
                }
            }
        }
        if pass == 2 && late_preview {
            app.dispatch(app::Command::PrintPreview);
        }
        if pass == 2 && std::env::var("FV_WINDOW_STATE").is_ok_and(|v| v == "groups") && app.docs.len() > 1 {
            app.new_group_after(1, 0, true);
            // `FV_WINDOW_ACTIVE=<group>`: the active record is that group's front one.
            if let Some(f) = std::env::var("FV_WINDOW_ACTIVE").ok().and_then(|v| v.parse::<usize>().ok()).and_then(|g| app.group_front(g)) {
                app.dispatch(app::Command::ActivateDoc(f));
            }
        }
        if pass == 1 && tabs {
            // (Once the record was drawn: opening it marks nothing.)
            app.docs[0].set.modified = true;
            if number("FV_WINDOW_GROUPS").is_some() {
                let (active, moved) = (app.active, app.docs[2..].iter().map(|d| d.serial).collect::<Vec<_>>());
                app.new_group_after(2, 0, true);
                for s in &moved[1..] {
                    let i = app.doc_by_serial(*s).expect("the record is open");
                    app.move_to_group(i, 1);
                }
                app.active = active;
            }
        }
        if pass == 2 {
            // The plane last activated (`FV_WINDOW_STATE=diff`: the differential one).
            let lp = app.last_plane();
            if let Some(b) = block.as_ref().and_then(|v| v.parse().ok().or_else(|| app.plane(lp).library.blocks.iter().position(|b| &b.name == v || &b.id == v))) {
                app.plane_mut(lp).block_idx = b;
                app.ensure_block_state(lp);
            }
        }
        pass += 1;
        app.frame_ui(ctx);
        // `FV_WINDOW_DRAGOUT=x,y,w,h[,bar]`: the drag feedback (the outline, or with `bar` the bar) over that rect.
        if let (true, Some(v)) = (pass > 2, std::env::var("FV_WINDOW_DRAGOUT").ok()) {
            let n: Vec<f32> = v.split(',').filter_map(|x| x.trim().parse().ok()).collect();
            if n.len() == 4 {
                views::drag_outline(ctx, Rect::from_min_size(Pos2::new(n[0], n[1]), Vec2::new(n[2], n[3])), !v.contains("bar"));
            }
        }
    };
    let c = match native {
        Some(native) => raster::render_native(size, native, |ctx| device_options(ctx, Some(native)), device_screen, Some(&fonts), passes, paint),
        None => raster::render_input(size, 1.0, Some(&fonts), passes, paint),
    };
    let rgba: Vec<u8> = c.px.iter().flat_map(|p| [p[0], p[1], p[2], 255]).collect();
    std::fs::write(path, util::png_rgba(c.w as u32, c.h as u32, &rgba)).unwrap();
}

/// `FV_LANES_DUMP=<file.png>`: the channel area alone (demo record, own fonts) at `FV_WINDOW_NATIVE` and
/// `FV_WINDOW_ZOOM`, `FV_WINDOW_SIZE` device pixels, in the state `FV_LANES_STATE`: `plain` (default), `resize` (a lane's
/// bottom border dragged down, the button held), `panel` (the panel's right edge dragged right, held), `drop` (a
/// channel dragged near the border between two lanes: the insertion line), `formats` (names in a mix of formats,
/// a lane whose zero line lies next to its border), `noband` (the difference band hidden) or
/// `visors` (В1, В2 and В3 shown, two numbers in the difference band).
#[test]
fn lanes_dump() {
    let Ok(path) = std::env::var("FV_LANES_DUMP") else { return };
    let native = std::env::var("FV_WINDOW_NATIVE").ok().and_then(|s| s.parse::<f32>().ok());
    chrome_dpi(native);
    let _lang = i18n::isolate();
    let mut app = demo(&[]);
    if let Some(p) = std::env::var("FV_WINDOW_ZOOM").ok().and_then(|s| s.parse::<u16>().ok()) {
        app.dispatch(app::Command::AreaScale(p));
    }
    let size = std::env::var("FV_WINDOW_SIZE").ok().and_then(|s| s.split_once(',').map(|(x, y)| Vec2::new(x.trim().parse().unwrap_or(1280.0), y.trim().parse().unwrap_or(720.0)))).unwrap_or(Vec2::new(1280.0, 720.0));
    let state = std::env::var("FV_LANES_STATE").unwrap_or_default();
    // `noband`: the difference band hidden (only the ruler under the last lane).
    if state == "noband" {
        app.active_doc_mut().unwrap().diff_band = false;
    }
    // `visors`: 50, 200 and 375 px (at 100 %) right of the panel (#510).
    if state == "visors" {
        let d = app.active_doc_mut().unwrap();
        (d.first, d.xscale, d.v_shown) = (0, Some(0.5), [true; 3]);
        (d.main_cursor, d.aux_cursor, d.v3_cursor) = (4, 16, 30);
    }
    // `formats`: the names in a mix of formats and a lane whose zero line lies next to its border (#453, #454).
    if state == "formats" {
        mixed_name_formats(&mut app);
    }
    // `hviz`: a formula channel under the first record channel, ГВ1 on the formula lane and ГВ2 on the record one.
    if state == "hviz" {
        app.append_computed(&[("X".into(), "Ua*2".into())]).unwrap();
        let d = app.active_doc_mut().unwrap();
        d.chans.iter_mut().skip(2).for_each(|c| c.visible = false);
        let mid = |v: &[f64]| v.iter().copied().filter(|x| x.is_finite()).fold((f64::MAX, f64::MIN), |(l, h), x| (l.min(x), h.max(x)));
        let (lo, hi) = mid(d.computed[0].shown_series());
        d.hviz[0] = app::HVizir { shown: true, chan: Some(app::ChanKey::Computed(0)), value: lo + (hi - lo) * 0.3 };
        d.hviz[1] = app::HVizir { shown: true, chan: Some(app::ChanKey::Analog(0)), value: 0.0 };
    }
    let rows = lanes::lane_layout(app.active_doc().unwrap());
    let left = laneheader::panel_width_in(app.active_doc().unwrap(), size.x);
    let top = |li: usize| rows[..li].iter().map(|r| r.h).sum::<f32>();
    let grip = |li: usize| Pos2::new(left / 2.0, top(li + 1) - dpi::zs(1.0));
    let ev = |pos, pressed| event::primary(pos, pressed);
    let mut passes: Vec<Vec<egui::Event>> = vec![vec![], vec![]];
    let mut drag = |from: Pos2, to: Pos2| {
        passes.push(vec![egui::Event::PointerMoved(from), ev(from, true)]);
        for k in 1..=24 {
            passes.push(vec![egui::Event::PointerMoved(from + (to - from) * (k as f32 / 24.0))]);
        }
        passes.extend([vec![], vec![]]);
    };
    match state.as_str() {
        "resize" => drag(grip(1), grip(1) + Vec2::new(0.0, dpi::zs(50.0))),
        "panel" => drag(Pos2::new(left - dpi::zs(1.0), dpi::zs(120.0)), Pos2::new(left + dpi::zs(80.0), dpi::zs(120.0))),
        "drop" => drag(Pos2::new(left / 2.0, top(0) + rows[0].h / 2.0), Pos2::new(left / 2.0, top(2) + dpi::zs(4.0))),
        _ => passes.push(vec![]),
    }
    let fonts = app_fonts();
    let paint = |ctx: &egui::Context| {
        egui::CentralPanel::default().frame(egui::Frame::none()).show(ctx, |ui| app.lanes_ui(ui));
        app.finish_drag_cursor(ctx);
    };
    let c = match native {
        Some(native) => raster::render_native(size, native, |ctx| device_options(ctx, Some(native)), device_screen, Some(&fonts), passes, paint),
        None => raster::render_input(size, 1.0, Some(&fonts), passes, paint),
    };
    let rgba: Vec<u8> = c.px.iter().flat_map(|p| [p[0], p[1], p[2], 255]).collect();
    std::fs::write(path, util::png_rgba(c.w as u32, c.h as u32, &rgba)).unwrap();
}

/// `FV_SNAP_DUMP=<folder>`: the lanes of the drawings of the visors that stand on something (#643, #351) at 100 and 150 %, the
/// button held: `change` (В1 on a change of the selected discrete channel), `fall` (В2 on the change back to 0), `peak` and
/// `low` (ГВ1 on a maximum, ГВ2 on a minimum), `alt` (ГВ1 at the same place, free).
#[test]
fn snap_dump() {
    let Ok(dir) = std::env::var("FV_SNAP_DUMP") else { return };
    let _lang = i18n::isolate();
    let fonts = app_fonts();
    // Five pixels a millisecond, of four samples: a small current, from 24 ms on a large one; a start at 36 ms.
    let n = 420;
    let cfg = format!("SYN,1,1999\n4,2A,2D\n1,IA Л-1,A,,А,0.001,0,0,-99999,99999,1,1,S\n2,IB Л-1,B,,А,0.001,0,0,-99999,99999,1,1,S\n1,Пуск ДЗ,,,0\n2,Вимкнення ВЛ,,,0\n50\n1\n4000,{n}\n01/01/2024,00:00:00.000000\n01/01/2024,00:00:00.000000\nASCII\n1\n");
    let mut dat = String::new();
    for k in 0..n {
        let t = k as f64 / 4.0;
        let wave = |deg: f64| (std::f64::consts::TAU * t / 20.0 + deg.to_radians()).sin();
        let ia = if t < 24.0 { 0.9 * wave(-50.0) } else { (4.6 + 2.0 * (-(t - 24.0) / 15.0).exp()) * wave(-40.0) };
        dat += &format!("{},{},{},{},{},{}\n", k + 1, k * 250, (ia * 1e3).round(), (4.0 * wave(-170.0) * 1e3).round(), u8::from((36.0..86.0).contains(&t)), u8::from((66.0..94.0).contains(&t)));
    }
    for (pct, dpi) in [(100, 96), (150, 144)] {
        for state in ["change", "fall", "peak", "low", "alt"] {
            dpi::set(dpi);
            let mut app = App::new();
            app.add_doc(app::Doc::new(fvb_core::comtrade::parse(&cfg, dat.as_bytes()).expect("the synthetic record"), "snap".into()));
            let level = state == "peak" || state == "low" || state == "alt";
            app.bind_visors = level;
            let d = app.active_doc_mut().unwrap();
            (d.first, d.xscale, d.y_analog, d.diff_band) = (0, Some(0.05), 150.0, false);
            (d.aux_cursor, d.v_shown) = (100, [false, state == "fall", false]);
            d.hviz[usize::from(state == "low")] = app::HVizir { shown: level, chan: level.then_some(app::ChanKey::Analog(0)), value: if level { 0.0 } else { f64::NAN } };
            if !level {
                d.selection = [app::ChanKey::Digital(0)].into();
            }
            let size = Vec2::new(dpi::s(794.0), dpi::s(400.0));
            let (d, rows) = (app.active_doc().unwrap(), lanes::lane_layout(app.active_doc().unwrap()));
            let (left, h) = (laneheader::panel_width_in(d, size.x), rows[0].h);
            let (lo, hi) = lanes::row_range(d, &rows[0]);
            let ms = |t: f32, y: f32| Pos2::new(left + dpi::s(5.0 * t), y);
            let (from, to) = match state {
                "change" => (ms(34.6, 0.8 * h), ms(34.6, 0.8 * h)),
                "fall" => (ms(25.0, 0.8 * h), ms(87.4, 0.8 * h)),
                "low" => (ms(5.0, oscgeom::value_y(0.0, 0.0, h, lo, hi)), ms(62.0, 0.8 * h)),
                _ => (ms(5.0, oscgeom::value_y(0.0, 0.0, h, lo, hi)), ms(54.0, 0.2 * h)),
            };
            let mut passes: Vec<Vec<egui::Event>> = vec![vec![], vec![], vec![egui::Event::PointerMoved(from), event::primary(from, true)], vec![]];
            let alt = egui::Modifiers { alt: state == "alt", ..Default::default() };
            passes.extend([vec![egui::Event::PointerMoved(to)], vec![], vec![]]);
            let mut pass = 0;
            let c = raster::render_input(size, 1.0, Some(&fonts), passes, |ctx| {
                // (The rasteriser's input holds no modifier keys.)
                if pass >= 4 {
                    ctx.input_mut(|i| i.modifiers = alt);
                }
                pass += 1;
                egui::CentralPanel::default().frame(egui::Frame::none()).show(ctx, |ui| app.lanes_ui(ui));
            });
            dpi::set(96);
            let rgba: Vec<u8> = c.px.iter().flat_map(|p| [p[0], p[1], p[2], 255]).collect();
            std::fs::write(std::path::Path::new(&dir).join(format!("{state}-{pct}.png")), util::png_rgba(c.w as u32, c.h as u32, &rgba)).unwrap();
        }
    }
}

/// `FV_TIME_ZOOM_DUMP=<folder>`: the lanes of the drawing of the stretch of time selected by Ctrl + the right button (#358) at 100
/// and 150 %: `band` (the button held), `back` (dragged to the left), `after` (let go), `close` (a stretch of six samples let go).
#[test]
fn time_zoom_dump() {
    let Ok(dir) = std::env::var("FV_TIME_ZOOM_DUMP") else { return };
    let _lang = i18n::isolate();
    let fonts = app_fonts();
    // Four pixels a millisecond, of four samples: a fault from 62 ms to 168 ms.
    let n = 1200;
    let mut cfg = String::from("SYN,1,1999\n3,3A,0D\n");
    for (i, (name, phase, unit)) in [("Ia Л-1", "A", "А"), ("Ua СШ-1", "A", "В"), ("Ub СШ-1", "B", "В")].iter().enumerate() {
        cfg += &format!("{},{name},{phase},,{unit},0.001,0,0,-9999999,9999999,1,1,S\n", i + 1);
    }
    cfg += &format!("50\n1\n4000,{n}\n01/01/2024,00:00:00.000000\n01/01/2024,00:00:00.000000\nASCII\n1\n");
    let mut dat = String::new();
    for k in 0..n {
        let t = k as f64 / 4.0;
        let wave = |deg: f64| (std::f64::consts::TAU * t / 20.0 + deg.to_radians()).sin();
        let (fault, after) = ((62.0..168.0).contains(&t), t >= 168.0);
        let ia = if after { 0.0 } else if fault { 9.0 * (1.0 - (t - 62.0) / 900.0) * wave(60.0) } else { 2.0 * wave(30.0) };
        dat += &format!("{},{},{},{},{}\n", k + 1, k * 250, (ia * 1e3).round(), (if fault { 24.0 } else { 58.0 } * wave(10.0) * 1e3).round(), (58.0 * wave(-110.0) * 1e3).round());
    }
    for (pct, dpi) in [(100, 96), (150, 144)] {
        for state in ["band", "back", "after", "close"] {
            dpi::set(dpi);
            let mut app = App::new();
            app.add_doc(app::Doc::new(fvb_core::comtrade::parse(&cfg, dat.as_bytes()).expect("the synthetic record"), "zoom".into()));
            let d = app.active_doc_mut().unwrap();
            (d.first, d.xscale, d.y_analog, d.diff_band, d.show_grid) = (0, Some(0.04), 112.0, false, true);
            (d.main_cursor, d.aux_cursor, d.v_shown, d.v1_placed) = (336, 784, [true, true, false], true);
            d.chans.iter_mut().for_each(|c| c.stats = app::StatRows { rms: true, ..Default::default() });
            d.set_panel_w(Some(250.0));
            d.selection = [app::ChanKey::Analog(0)].into();
            let size = Vec2::new(dpi::s(1210.0), dpi::s(366.0 + 16.0));
            let left = laneheader::panel_width_set(app.active_doc().unwrap(), size.x, app.active_doc().unwrap().panel_w);
            let ms = |t: f32| Pos2::new(left + dpi::s(4.0 * t), dpi::s(50.0));
            let (from, to) = match state {
                "back" => (ms(110.0), ms(50.0)),
                "close" => (ms(62.0), ms(63.5)),
                _ => (ms(50.0), ms(110.0)),
            };
            let ctrl = egui::Modifiers::CTRL;
            let button = |at, down| event::button_mod(at, egui::PointerButton::Secondary, down, ctrl);
            let mut passes: Vec<Vec<egui::Event>> = vec![vec![], vec![], vec![egui::Event::PointerMoved(from)], vec![button(from, true)], vec![egui::Event::PointerMoved(to)], vec![]];
            if state == "after" || state == "close" {
                passes.extend([vec![button(to, false)], vec![], vec![]]);
            }
            let c = raster::render_input(size, 1.0, Some(&fonts), passes, |ctx| {
                egui::CentralPanel::default().frame(egui::Frame::none()).show(ctx, |ui| app.lanes_ui(ui));
            });
            dpi::set(96);
            let rgba: Vec<u8> = c.px.iter().flat_map(|p| [p[0], p[1], p[2], 255]).collect();
            std::fs::write(std::path::Path::new(&dir).join(format!("{state}-{pct}.png")), util::png_rgba(c.w as u32, c.h as u32, &rgba)).unwrap();
        }
    }
}

/// `FV_DIAGRAM_DUMP=<folder>`: the vector diagram's window (#530) in every state of its layout, at 100 % and 165 %, a
/// synthetic record's channels in it: `<state>-<pct>.png`. `window…` its content in a window of its own, `docked…` the
/// whole main window. `FV_DIAGRAM_ONLY=<text>`: the states with that in their name.
#[test]
fn diagram_window_dump() {
    use diagwin::ListId;
    use docking::{Edge, Spot};
    let Ok(dir) = std::env::var("FV_DIAGRAM_DUMP") else { return };
    let only = std::env::var("FV_DIAGRAM_ONLY").unwrap_or_default();
    let _lang = i18n::isolate();
    if let Ok(code) = std::env::var("FV_WINDOW_LANG") {
        assert!(i18n::set_language(&code), "unknown language {code}");
    }
    #[derive(Clone, Copy)]
    enum At {
        /// A window of its own, its content that large.
        Own(f32, f32),
        /// Docked at that edge, that deep.
        Docked(Edge, f32),
    }
    /// A state: its name, the place, how many currents and voltages, «Назви», the list open.
    type State = (&'static str, At, (usize, usize), bool, Option<ListId>);
    let fonts = app_fonts();
    let window = At::Own(1080.0, 680.0);
    let docked = At::Docked(Edge::Right, 360.0);
    let states: [State; 19] = [
        ("window-9", window, (3, 6), true, None),
        ("window-9-nameless", window, (3, 6), false, None),
        ("window-24", window, (12, 12), true, None),
        ("window-24-nameless", window, (12, 12), false, None),
        ("window-list-channels", window, (12, 12), false, Some(ListId::Channels)),
        ("window-list-angle", window, (12, 12), false, Some(ListId::Angle)),
        ("window-list-visor", window, (3, 6), true, Some(ListId::Visor)),
        ("window-narrow", At::Own(420.0, 600.0), (12, 12), true, None),
        ("window-small", At::Own(200.0, 260.0), (3, 6), true, None),
        ("window-small-list", At::Own(220.0, 200.0), (12, 12), true, Some(ListId::Channels)),
        ("window-empty", window, (0, 0), true, None),
        ("docked-9", docked, (3, 6), true, None),
        ("docked-24", docked, (12, 12), false, None),
        ("docked-24-names", docked, (12, 12), true, None),
        ("docked-list-channels", docked, (12, 12), true, Some(ListId::Channels)),
        ("docked-bottom", At::Docked(Edge::Bottom, 200.0), (12, 12), true, None),
        ("docked-bottom-low", At::Docked(Edge::Bottom, 130.0), (3, 6), true, None),
        ("docked-bottom-9", At::Docked(Edge::Bottom, 200.0), (3, 6), true, None),
        ("docked-bottom-list", At::Docked(Edge::Bottom, 200.0), (12, 12), true, Some(ListId::Channels)),
    ];
    for (pct, dpi) in [(100, 96), (165, 158)] {
        for (name, at, (i, u), names, list) in states.iter().filter(|s| s.0.contains(&only)) {
            dpi::set(dpi);
            let mut app = if i + u == 0 { App::new() } else { testkit::phasor_app(&testkit::phasor_chans(*i, *u)) };
            app.chrome.own_caption = true;
            let p = PaneId::VECTOR;
            // The start-up reading: the first current is the reference.
            app.track_settings();
            if let Some(d) = app.active_doc() {
                app.insts[p].opts.vec_angle_ref = Some(d.osc.analog[0].id.clone());
            }
            app.insts[p].opts.vec_names = *names;
            for q in [PaneId::CIRCLE, PaneId::DIFFERENTIAL, PaneId::FREQUENCY] {
                app.panes.set(q, false);
            }
            if let Some(d) = app.active_doc_mut() {
                d.v_shown = [true; 3];
            }
            if let Some(id) = list {
                app.open_diag_menu(p, *id, Pos2::ZERO);
            }
            let size = match at {
                At::Own(w, h) => Vec2::new(dpi::s(*w), dpi::s(*h)),
                At::Docked(edge, deep) => {
                    app.dock.docks[p].spot = Spot::Edge { edge: *edge, outer: true };
                    app.dock.docks[p].extent = Some(dpi::s(*deep));
                    Vec2::new(dpi::s(1320.0), dpi::s(860.0))
                }
            };
            let passes: Vec<Vec<egui::Event>> = vec![vec![]; 6];
            let c = raster::render_input(size, 1.0, Some(&fonts), passes, |ctx| match at {
                At::Own(..) => {
                    app.outside.drawing = Some(p);
                    egui::CentralPanel::default().frame(egui::Frame::none().fill(theme::WINDOW)).show(ctx, |ui| app.vector_pane(ui, p));
                    app.diagram_popup(ctx);
                    app.outside.drawing = None;
                }
                At::Docked(..) => app.frame_ui(ctx),
            });
            dpi::set(96);
            let rgba: Vec<u8> = c.px.iter().flat_map(|p| [p[0], p[1], p[2], 255]).collect();
            std::fs::write(std::path::Path::new(&dir).join(format!("{name}-{pct}.png")), util::png_rgba(c.w as u32, c.h as u32, &rgba)).unwrap();
        }
    }
}

/// `FV_DIAGRAM_DUMP=<folder>`: the frequency diagram's window (#531) as [`diagram_window_dump`] has the vector diagram's:
/// `freq-<state>-<pct>.png`.
#[test]
fn frequency_window_dump() {
    use diagram::{DiagCmd, FreqValues};
    use diagwin::ListId;
    use docking::{Edge, Spot};
    let Ok(dir) = std::env::var("FV_DIAGRAM_DUMP") else { return };
    let only = std::env::var("FV_DIAGRAM_ONLY").unwrap_or_default();
    let _lang = i18n::isolate();
    if let Ok(code) = std::env::var("FV_WINDOW_LANG") {
        assert!(i18n::set_language(&code), "unknown language {code}");
    }
    #[derive(Clone, Copy)]
    enum At {
        Own(f32, f32),
        Docked(Edge, f32),
    }
    /// A state: its name, the place, how many currents and voltages, the list open, the commands run before.
    type State = (&'static str, At, (usize, usize), Option<ListId>, &'static [DiagCmd]);
    let window = At::Own(1080.0, 680.0);
    let (right, bottom) = (At::Docked(Edge::Right, 360.0), At::Docked(Edge::Bottom, 200.0));
    let states: [State; 23] = [
        ("window-6", window, (3, 3), None, &[]),
        ("window-6-absolute", window, (3, 3), None, &[DiagCmd::FreqValues(FreqValues::OfRms), DiagCmd::FreqValues(FreqValues::Absolute)]),
        ("window-1", window, (1, 0), None, &[]),
        ("window-24", window, (12, 12), None, &[]),
        ("window-3-periods", window, (3, 3), None, &[DiagCmd::FreqPeriods(3), DiagCmd::FreqHarmonics(30)]),
        ("window-many-harmonics", window, (3, 3), None, &[DiagCmd::FreqPeriods(10), DiagCmd::FreqHarmonics(100)]),
        ("window-list-channels", window, (12, 12), Some(ListId::Channels), &[]),
        ("window-list-visor", window, (3, 3), Some(ListId::Visor), &[]),
        ("window-list-values", window, (3, 3), Some(ListId::Values), &[]),
        ("window-empty", window, (0, 0), None, &[]),
        ("window-hidden", window, (3, 3), None, &[DiagCmd::ShowAll(false)]),
        ("window-narrow", At::Own(420.0, 600.0), (12, 12), None, &[]),
        ("window-small", At::Own(200.0, 260.0), (3, 3), None, &[]),
        ("docked-6", right, (3, 3), None, &[]),
        ("docked-24", right, (12, 12), None, &[]),
        ("docked-list-channels", right, (12, 12), Some(ListId::Channels), &[]),
        ("docked-list-visor", right, (3, 3), Some(ListId::Visor), &[]),
        ("docked-list-values", right, (3, 3), Some(ListId::Values), &[]),
        ("docked-bottom-6", bottom, (3, 3), None, &[]),
        ("docked-bottom-24", bottom, (12, 12), None, &[]),
        ("docked-bottom-list", bottom, (12, 12), Some(ListId::Channels), &[]),
        ("docked-bottom-low", At::Docked(Edge::Bottom, 130.0), (3, 3), None, &[]),
        ("docked-bottom-145", At::Docked(Edge::Bottom, 145.0), (3, 3), None, &[]),
    ];
    let fonts = app_fonts();
    let p = PaneId::FREQUENCY;
    for (pct, dpi) in [(100, 96), (165, 158)] {
        for (name, at, (i, u), list, cmds) in states.iter().filter(|s| s.0.contains(&only)) {
            dpi::set(dpi);
            let mut app = if i + u == 0 { App::new() } else { testkit::spectrum_app(&testkit::phasor_chans(*i, *u), 50) };
            app.chrome.own_caption = true;
            app.track_settings();
            for q in [PaneId::CIRCLE, PaneId::DIFFERENTIAL, PaneId::VECTOR] {
                app.panes.set(q, false);
            }
            app.panes.set(p, true);
            if let Some(d) = app.active_doc_mut() {
                d.v_shown = [true; 3];
            }
            for c in cmds.iter() {
                app.diag_cmd(p, c.clone());
            }
            if let Some(id) = list {
                app.open_diag_menu(p, *id, Pos2::ZERO);
            }
            let size = match at {
                At::Own(w, h) => Vec2::new(dpi::s(*w), dpi::s(*h)),
                At::Docked(edge, deep) => {
                    app.dock.docks[p].spot = Spot::Edge { edge: *edge, outer: true };
                    app.dock.docks[p].extent = Some(dpi::s(*deep));
                    Vec2::new(dpi::s(1320.0), dpi::s(860.0))
                }
            };
            let passes: Vec<Vec<egui::Event>> = vec![vec![]; 6];
            let c = raster::render_input(size, 1.0, Some(&fonts), passes, |ctx| match at {
                At::Own(..) => {
                    app.outside.drawing = Some(p);
                    egui::CentralPanel::default().frame(egui::Frame::none().fill(theme::WINDOW)).show(ctx, |ui| app.frequency_pane(ui, p));
                    app.diagram_popup(ctx);
                    app.outside.drawing = None;
                }
                At::Docked(..) => app.frame_ui(ctx),
            });
            dpi::set(96);
            let rgba: Vec<u8> = c.px.iter().flat_map(|p| [p[0], p[1], p[2], 255]).collect();
            std::fs::write(std::path::Path::new(&dir).join(format!("freq-{name}-{pct}.png")), util::png_rgba(c.w as u32, c.h as u32, &rgba)).unwrap();
        }
    }
}

/// `FV_PLANE_DUMP=<folder>`: the circle and the differential diagram's window (#532) in every state of their layouts, at
/// 100 % and 165 %, with synthetic channels: `<state>-<pct>.png`. `window…` its content in a window of its own, `docked…`
/// the whole main window. `FV_PLANE_ONLY=<text>`: the states with that in their name.
#[test]
fn plane_window_dump() {
    use diagwin::ListId;
    use docking::{Edge, Spot};
    use testkit::PlaneChans;
    let Ok(dir) = std::env::var("FV_PLANE_DUMP") else { return };
    let only = std::env::var("FV_PLANE_ONLY").unwrap_or_default();
    let _lang = i18n::isolate();
    if let Ok(code) = std::env::var("FV_WINDOW_LANG") {
        assert!(i18n::set_language(&code), "unknown language {code}");
    }
    #[derive(Clone, Copy, PartialEq)]
    enum At {
        /// A window of its own, its content that large.
        Own(f32, f32),
        /// Docked at that edge, that deep.
        Docked(Edge, f32),
    }
    /// What a state differs in.
    #[derive(Clone, Copy)]
    struct State {
        name: &'static str,
        pane: PaneId,
        at: At,
        n: PlaneChans,
        readout: u8,
        /// The characteristics beside a docked plane.
        chars: bool,
        /// The characteristics' block by its place in the library, 0 none.
        block: usize,
        list: Option<ListId>,
        /// The zoom, and whether a rectangle left it.
        zoom: Option<(f64, bool)>,
        /// «Показати все» pressed after that.
        all: bool,
    }
    let (circle, diff) = (PaneId::CIRCLE, PaneId::DIFFERENTIAL);
    let window = At::Own(1080.0, 680.0);
    let docked = At::Docked(Edge::Right, 360.0);
    let low = At::Docked(Edge::Bottom, 200.0);
    let n = |ohms, powers, pairs| PlaneChans { ohms, powers, pairs };
    let c = State { name: "", pane: circle, at: window, n: n(3, 0, 0), readout: 2, chars: false, block: 1, list: None, zoom: None, all: false };
    let d = State { pane: diff, n: n(0, 0, 3), block: 1, ..c };
    let states = [
        State { name: "window-circle", ..c },
        State { name: "window-circle-power", n: n(0, 2, 0), ..c },
        State { name: "window-circle-both", n: n(1, 2, 0), ..c },
        State { name: "window-circle-both-reim", n: n(1, 2, 0), readout: 1, ..c },
        State { name: "window-circle-zoomed", zoom: Some((2.25, false)), ..c },
        State { name: "window-circle-fitted", zoom: Some((3.0, true)), ..c },
        State { name: "window-circle-many", n: n(6, 6, 0), ..c },
        State { name: "window-circle-none", n: n(0, 0, 0), ..c },
        State { name: "window-circle-values-off", readout: 0, ..c },
        State { name: "window-circle-list-channels", n: n(6, 6, 0), list: Some(ListId::Channels), ..c },
        State { name: "window-circle-list-visors", list: Some(ListId::Visor), ..c },
        State { name: "window-circle-list-values", list: Some(ListId::Values), ..c },
        State { name: "window-circle-narrow", at: At::Own(420.0, 600.0), ..c },
        State { name: "window-circle-small", at: At::Own(220.0, 260.0), ..c },
        State { name: "window-diff", ..d },
        State { name: "window-diff-list-channels", list: Some(ListId::Channels), ..d },
        State { name: "docked-circle", at: docked, readout: 1, ..c },
        State { name: "docked-circle-both", at: docked, n: n(1, 2, 0), ..c },
        State { name: "docked-circle-chars", at: At::Docked(Edge::Right, 360.0), readout: 1, chars: true, ..c },
        State { name: "docked-circle-chars-narrow", at: At::Docked(Edge::Right, 240.0), chars: true, ..c },
        State { name: "docked-circle-list-channels", at: docked, n: n(6, 6, 0), list: Some(ListId::Channels), ..c },
        State { name: "docked-circle-many", at: docked, n: n(6, 6, 0), ..c },
        State { name: "docked-circle-bottom", at: low, ..c },
        State { name: "docked-circle-bottom-chars", at: low, chars: true, ..c },
        State { name: "docked-circle-bottom-low", at: At::Docked(Edge::Bottom, 130.0), ..c },
        State { name: "docked-diff", at: docked, ..d },
        State { name: "docked-diff-chars", at: At::Docked(Edge::Right, 360.0), chars: true, ..d },
        State { name: "docked-diff-bottom", at: low, ..d },
        State { name: "docked-circle-part", at: At::Docked(Edge::Right, 494.0), zoom: Some((2.25, false)), ..c },
        State { name: "docked-circle-all", at: At::Docked(Edge::Right, 494.0), zoom: Some((2.25, false)), all: true, ..c },
        State { name: "docked-diff-part", at: At::Docked(Edge::Right, 494.0), zoom: Some((2.25, false)), ..d },
        State { name: "docked-diff-all", at: At::Docked(Edge::Right, 494.0), zoom: Some((2.25, false)), all: true, ..d },
        State { name: "window-circle-all", all: true, ..c },
        State { name: "window-circle-both-all", n: n(1, 2, 0), all: true, ..c },
        State { name: "docked-circle-bottom-all", at: low, all: true, ..c },
        State { name: "docked-circle-narrow-all", at: At::Docked(Edge::Right, 240.0), all: true, ..c },
    ];
    let fonts = app_fonts();
    for (pct, dpi) in [(100, 96), (165, 158)] {
        for st in states.iter().filter(|s| s.name.contains(&only)) {
            for record in [true, false] {
                if !record && st.name != "window-circle" && st.name != "docked-diff" {
                    continue;
                }
                dpi::set(dpi);
                let mut app = if record { testkit::plane_app(st.n) } else { App::new() };
                app.chrome.own_caption = true;
                let p = st.pane;
                app.track_settings();
                for q in [PaneId::VECTOR, PaneId::CIRCLE, PaneId::DIFFERENTIAL, PaneId::FREQUENCY] {
                    app.panes.set(q, q == p);
                }
                app.plane_mut(p).block_idx = st.block;
                app.ensure_block_state(p);
                let o = &mut app.insts[p].opts;
                (o.circle_readout, o.diff_values, o.circle_between_cursors, o.diff_between) = (st.readout, st.readout != 0, true, true);
                app.diag.chars_shown = st.chars;
                if let Some((z, fit)) = st.zoom {
                    let v = &mut app.insts[p].view;
                    (v.z, v.ox, v.oy) = (z, -4, 5);
                    v.fit = fit.then_some(diagram::Fit { upc: [0.613, 0.0], mag: z, sub: [0.3, -0.2] });
                }
                if let Some(id) = st.list {
                    app.open_diag_menu(p, id, Pos2::ZERO);
                }
                let size = match st.at {
                    At::Own(w, h) => Vec2::new(dpi::s(w), dpi::s(h)),
                    At::Docked(edge, deep) => {
                        app.dock.docks[p].spot = Spot::Edge { edge, outer: true };
                        app.dock.docks[p].extent = Some(dpi::s(deep));
                        Vec2::new(dpi::s(1320.0), dpi::s(860.0))
                    }
                };
                let mut pass = 0;
                let c = raster::render_input(size, 1.0, Some(&fonts), vec![vec![]; 6], |ctx| {
                    pass += 1;
                    if st.all && pass == 3 {
                        app.diag_cmd(p, diagram::DiagCmd::ShowDrawn);
                    }
                    match st.at {
                        At::Own(..) => {
                            app.outside.drawing = Some(p);
                            egui::CentralPanel::default().frame(egui::Frame::none().fill(theme::WINDOW)).show(ctx, |ui| app.plane_pane(ui, p));
                            app.diagram_popup(ctx);
                            app.outside.drawing = None;
                        }
                        At::Docked(..) => app.frame_ui(ctx),
                    }
                });
                dpi::set(96);
                let rgba: Vec<u8> = c.px.iter().flat_map(|p| [p[0], p[1], p[2], 255]).collect();
                let name = if record { st.name.to_string() } else { format!("{}-norecord", st.name) };
                std::fs::write(std::path::Path::new(&dir).join(format!("{name}-{pct}.png")), util::png_rgba(c.w as u32, c.h as u32, &rgba)).unwrap();
            }
        }
    }
}

/// `FV_NAMES_DUMP=<folder>`: the diagrams without their values (#586), at 100 % and 165 %: `<state>-<pct>.png`, each the
/// content of a window of its own or of a docked pane; `…-names` with «Назви» on, else with the list of names;
/// `…-primary` with primary voltages, `…-values…` with the values on; `scales-<n>`: five pairs of scales.
/// `FV_NAMES_ONLY=<text>`: the states with that in their name; `FV_WINDOW_LANG` the language.
#[test]
fn names_list_dump() {
    use docking::{Edge, Spot};
    use testkit::PlaneChans;
    let Ok(dir) = std::env::var("FV_NAMES_DUMP") else { return };
    let only = std::env::var("FV_NAMES_ONLY").unwrap_or_default();
    let _lang = i18n::isolate();
    if let Ok(code) = std::env::var("FV_WINDOW_LANG") {
        assert!(i18n::set_language(&code), "unknown language {code}");
    }
    let (v, c, d) = (PaneId::VECTOR, PaneId::CIRCLE, PaneId::DIFFERENTIAL);
    let (own, right, bottom) = (None, Some(Edge::Right), Some(Edge::Bottom));
    /// A state: its name, the diagram, where it is docked, its size, how many channels, «Назви».
    type State = (&'static str, PaneId, Option<Edge>, (f32, f32), usize, bool);
    let states: [State; 25] = [
        ("vector-6-window-names", v, own, (740.0, 820.0), 3, true),
        ("vector-6-window", v, own, (740.0, 820.0), 3, false),
        ("vector-6-docked-names", v, right, (360.0, 610.0), 3, true),
        ("vector-6-docked", v, right, (360.0, 610.0), 3, false),
        ("vector-20-wide", v, own, (1080.0, 680.0), 10, false),
        ("vector-20-wide-names", v, own, (1080.0, 680.0), 10, true),
        ("vector-20-high", v, own, (740.0, 820.0), 10, false),
        ("vector-20-small", v, own, (560.0, 420.0), 10, false),
        ("vector-20-tiny", v, own, (420.0, 300.0), 10, false),
        ("vector-20-docked", v, right, (360.0, 610.0), 10, false),
        ("vector-20-docked-half", v, right, (360.0, 390.0), 10, false),
        ("vector-20-bottom", v, bottom, (1060.0, 270.0), 10, false),
        ("vector-20-docked-primary", v, right, (360.0, 690.0), 10, false),
        ("vector-6-window-primary", v, own, (740.0, 820.0), 3, false),
        ("vector-6-window-values-primary", v, own, (1080.0, 680.0), 3, true),
        ("vector-20-narrow-names", v, right, (205.0, 440.0), 10, true),
        ("circle-3-window-names", c, own, (1080.0, 680.0), 3, true),
        ("circle-3-window", c, own, (1080.0, 680.0), 3, false),
        ("circle-10-window", c, own, (1080.0, 680.0), 10, false),
        ("circle-3-docked", c, right, (360.0, 690.0), 3, false),
        ("circle-10-docked", c, right, (360.0, 690.0), 10, false),
        ("circle-10-bottom", c, bottom, (1060.0, 220.0), 10, false),
        ("differential-3-window-names", d, own, (1080.0, 680.0), 3, true),
        ("differential-3-window", d, own, (1080.0, 680.0), 3, false),
        ("differential-3-docked", d, right, (360.0, 690.0), 3, false),
    ];
    let fonts = app_fonts();
    for (pct, dpi) in [(100, 96), (165, 158)] {
        for (name, p, edge, (w, h), n, names) in states.into_iter().filter(|s| s.0.contains(&only)) {
            dpi::set(dpi);
            let mut app = if p == v { testkit::phasor_app(&testkit::phasor_chans(n, n)) } else { testkit::plane_app(PlaneChans { ohms: n, powers: 0, pairs: n }) };
            app.track_settings();
            // The voltages of a 110 kV line.
            if name.ends_with("-primary") {
                app.docs[0].analysis.phasors.iter_mut().skip(n).flatten().for_each(|z| *z *= 1100.0);
            }
            if let Some(edge) = edge {
                app.dock.docks[p].spot = Spot::Edge { edge, outer: true };
            }
            if p != v {
                app.plane_mut(p).block_idx = 1;
                app.ensure_block_state(p);
            }
            let o = &mut app.insts[p].opts;
            (o.vec_show_values, o.circle_readout, o.diff_values) = (name.contains("-values"), 0, false);
            (o.vec_names, o.circle_names, o.diff_names) = (names, names, names);
            o.vec_angle_ref = (p == v).then(|| "IA Л-1".to_string());
            let c = raster::render_input(Vec2::new(dpi::s(w), dpi::s(h)), 1.0, Some(&fonts), vec![vec![]; 6], |ctx| {
                app.outside.drawing = edge.is_none().then_some(p);
                egui::CentralPanel::default().frame(egui::Frame::none().fill(theme::WINDOW)).show(ctx, |ui| if p == v { app.vector_pane(ui, p) } else { app.plane_pane(ui, p) });
                app.outside.drawing = None;
            });
            dpi::set(96);
            let rgba: Vec<u8> = c.px.iter().flat_map(|p| [p[0], p[1], p[2], 255]).collect();
            std::fs::write(std::path::Path::new(&dir).join(format!("{name}-{pct}.png")), util::png_rgba(c.w as u32, c.h as u32, &rgba)).unwrap();
        }
    }
    if !"scales".contains(&only) && !only.contains("scales") {
        return;
    }
    // The frame of the scales with five pairs of them, in a pane of the usual width.
    for (k, (i, u)) in [(1.0, 1.0), (1.0, 1100.0), (0.1, 1e-5), (260.0, 2.6), (0.0, 0.0)].into_iter().enumerate() {
        let mut app = testkit::phasor_app(&testkit::phasor_chans(3, 3));
        app.dock.docks[v].spot = Spot::Edge { edge: Edge::Right, outer: true };
        app.docs[0].analysis.phasors.iter_mut().enumerate().for_each(|(c, z)| z.iter_mut().for_each(|z| *z *= if c < 3 { i } else { u }));
        (app.insts[v].opts.vec_show_values, app.insts[v].opts.vec_names) = (false, false);
        let c = raster::render_input(Vec2::new(360.0, 610.0), 1.0, Some(&fonts), vec![vec![]; 6], |ctx| {
            egui::CentralPanel::default().frame(egui::Frame::none().fill(theme::WINDOW)).show(ctx, |ui| app.vector_pane(ui, v));
        });
        let rgba: Vec<u8> = c.px.iter().flat_map(|p| [p[0], p[1], p[2], 255]).collect();
        std::fs::write(std::path::Path::new(&dir).join(format!("scales-{k}.png")), util::png_rgba(c.w as u32, c.h as u32, &rgba)).unwrap();
    }
}

/// `FV_TABLE_DUMP=<file.png>`: a diagram pane alone with its values table (#445): `FV_TABLE_PANE=vector` (default) or
/// `circle` (the polar readout), the demo record's first three channels shown, В1 placed, `FV_WINDOW_SIZE` device
/// pixels at `FV_WINDOW_NATIVE`, language `FV_WINDOW_LANG`.
#[test]
fn diagram_table_dump() {
    let Ok(path) = std::env::var("FV_TABLE_DUMP") else { return };
    let native = std::env::var("FV_WINDOW_NATIVE").ok().and_then(|s| s.parse::<f32>().ok());
    chrome_dpi(native);
    let _lang = i18n::isolate();
    if let Ok(code) = std::env::var("FV_WINDOW_LANG") {
        assert!(i18n::set_language(&code), "unknown language {code}");
    }
    let circle = std::env::var("FV_TABLE_PANE").is_ok_and(|p| p == "circle");
    let pane = if circle { PaneId::CIRCLE } else { PaneId::VECTOR };
    let mut app = demo(&[app::Command::ActivatePane(pane), app::Command::ToggleVizir(0)]);
    app.insts[PaneId::VECTOR].opts.vec_show_values = true;
    app.insts[PaneId::CIRCLE].opts.circle_readout = 2;
    for c in app.active_doc_mut().unwrap().chans.iter_mut().take(3) {
        c.on_vector = true;
        c.on_circle = true;
    }
    // `FV_TABLE_REAL=1`: long channel names and values of real length (volts, milliamps, angles like -156.34 degrees).
    if std::env::var_os("FV_TABLE_REAL").is_some() {
        let names = ["Напруга фази A шини 110 кВ", "Напруга фази B шини 110 кВ", "Напруга фази C шини 110 кВ (резерв)", "Струм фази A лінії Л-110 до підстанції", "Струм фази B лінії Л-110", "Струм фази C лінії Л-110"];
        let vals = [(57.73, 119.60), (60.17, -156.34), (62.74, -0.47), (0.12345, -36.87), (0.14892, 83.13), (0.17345, -156.34)];
        let d = app.active_doc_mut().unwrap();
        for (i, (mag, deg)) in vals.into_iter().enumerate() {
            d.osc.analog[i].id = names[i].to_string();
            d.osc.analog[i].unit = if i < 3 { "V" } else { "A" }.to_string();
            let z = num_complex::Complex64::from_polar(mag, f64::to_radians(deg));
            d.analysis.phasors[i].iter_mut().for_each(|p| *p = z);
            d.chans[i].on_vector = true;
        }
    }
    let size = std::env::var("FV_WINDOW_SIZE").ok().and_then(|s| s.split_once(',').map(|(x, y)| Vec2::new(x.trim().parse().unwrap_or(450.0), y.trim().parse().unwrap_or(700.0)))).unwrap_or(Vec2::new(450.0, 700.0));
    let fonts = app_fonts();
    let paint = |ctx: &egui::Context| {
        egui::CentralPanel::default().frame(egui::Frame::none().fill(egui::Color32::WHITE)).show(ctx, |ui| {
            if circle {
                app.plane_page(ui, PaneId::CIRCLE);
            } else {
                app.vector_page(ui, PaneId::VECTOR);
            }
        });
    };
    let passes: Vec<Vec<egui::Event>> = vec![vec![], vec![], vec![]];
    let c = match native {
        Some(native) => raster::render_native(size, native, |ctx| device_options(ctx, Some(native)), device_screen, Some(&fonts), passes, paint),
        None => raster::render_input(size, 1.0, Some(&fonts), passes, paint),
    };
    let rgba: Vec<u8> = c.px.iter().flat_map(|p| [p[0], p[1], p[2], 255]).collect();
    std::fs::write(path, util::png_rgba(c.w as u32, c.h as u32, &rgba)).unwrap();
}

/// #424: dumps of a circle plane whose characteristic circle crosses the grid edge (clipped to the grid) and of the zoom
/// rectangle being drawn, at 100 % and 165 %. Writes `<FV_DIAG_ZOOM_DUMP>/circle-<state>-<pct>.png`; does nothing unset.
#[test]
fn diag_zoom_dumps() {
    let Some(dir) = std::env::var_os("FV_DIAG_ZOOM_DUMP") else { return };
    let fonts = app_fonts();
    for (dpi_v, native, pct) in [(96u32, 1.0f32, 100), (158, 1.65, 165)] {
        for state in ["clipped", "rect", "fitted"] {
            dpi::set(dpi_v);
            let mut app = demo(&[]);
            let b = app.plane(PaneId::CIRCLE).library.blocks.iter().position(|b| b.id == "Защита генераторов").expect("the shipped block");
            app.plane_mut(PaneId::CIRCLE).block_idx = b;
            app.ensure_block_state(PaneId::CIRCLE);
            app.insts[PaneId::CIRCLE].view.z = 3.0;
            (app.insts[PaneId::CIRCLE].view.ox, app.insts[PaneId::CIRCLE].view.oy) = if state == "clipped" { (14, 14) } else { (0, 0) };
            let size = Vec2::new(700.0 * native, 500.0 * native);
            let at = Pos2::new(250.0, 200.0);
            let to = Pos2::new(450.0, 330.0);
            let ev = |pos, pressed| event::button(pos, egui::PointerButton::Secondary, pressed);
            let mut passes: Vec<Vec<egui::Event>> = vec![vec![]; 3];
            if state != "clipped" {
                passes.push(vec![egui::Event::PointerMoved(at), ev(at, true)]);
                for k in 1..=6 {
                    passes.push(vec![egui::Event::PointerMoved(at + (to - at) * (k as f32 / 6.0))]);
                }
            }
            if state == "fitted" {
                // Released: the view becomes the rectangle, at its own (non-round) scale.
                passes.push(vec![ev(to, false)]);
                passes.extend(vec![vec![]; 3]);
            }
            let c = raster::render_native(size, native, |ctx| device_options_on(true, ctx, Some(native)), device_screen, Some(&fonts), passes, |ctx| {
                egui::CentralPanel::default().frame(egui::Frame::none()).show(ctx, |ui| { app.plane_pane(ui, PaneId::CIRCLE); });
            });
            let rgba: Vec<u8> = c.px.iter().flat_map(|p| [p[0], p[1], p[2], 255]).collect();
            std::fs::write(std::path::Path::new(&dir).join(format!("circle-{state}-{pct}.png")), util::png_rgba(c.w as u32, c.h as u32, &rgba)).unwrap();
        }
    }
    dpi::set(96);
}

/// diff-pan (0.9.0): dumps of a narrow differential plane, zoomed by a rectangle (`zoomed`), then panned by a long
/// middle drag towards larger Ires and Idiff (`panned`), and a narrow, short one zoomed (`short`), at 100 % and 165 %.
/// Writes `<FV_DIFF_PAN_DUMP>/diff-<state>-<pct>.png`; does nothing unset.
#[test]
fn diff_pan_dumps() {
    let Some(dir) = std::env::var_os("FV_DIFF_PAN_DUMP") else { return };
    let fonts = app_fonts();
    for (dpi_v, native, pct) in [(96u32, 1.0f32, 100), (158, 1.65, 165)] {
        for state in ["zoomed", "panned", "short"] {
            dpi::set(dpi_v);
            let mut app = demo(&[]);
            let pane = PaneId::DIFFERENTIAL;
            let lib = &app.plane(pane).library;
            let b = (0..lib.blocks.len()).find(|&b| !lib.blocks[b].characteristics.is_empty()).expect("a differential block");
            app.plane_mut(pane).block_idx = b;
            app.ensure_block_state(pane);
            let (w, h) = if state == "short" { (230.0, 200.0) } else { (260.0, 420.0) };
            let size = Vec2::new(w * native, h * native);
            let ev = |pos, button, pressed| event::button(pos, button, pressed);
            let (sec, mid) = (egui::PointerButton::Secondary, egui::PointerButton::Middle);
            // A rectangle about 1/1.6 of the plot around its middle.
            let (cx, cy) = (w / 2.0, if state == "short" { 80.0 } else { 160.0 });
            let (at, to) = (Pos2::new(cx - w * 0.29, cy - h * 0.18), Pos2::new(cx + w * 0.29, cy + h * 0.18));
            let mut passes: Vec<Vec<egui::Event>> = vec![vec![]; 3];
            passes.push(vec![egui::Event::PointerMoved(at), ev(at, sec, true)]);
            for k in 1..=6 {
                passes.push(vec![egui::Event::PointerMoved(at + (to - at) * (k as f32 / 6.0))]);
            }
            passes.push(vec![ev(to, sec, false)]);
            passes.extend(vec![vec![]; 3]);
            if state == "panned" {
                let p = Pos2::new(cx, cy);
                passes.push(vec![egui::Event::PointerMoved(p), ev(p, mid, true)]);
                for k in 1..=12 {
                    passes.push(vec![egui::Event::PointerMoved(p + Vec2::new(-30.0, 30.0) * k as f32)]);
                }
                passes.push(vec![ev(p + Vec2::new(-360.0, 360.0), mid, false)]);
                passes.extend(vec![vec![]; 3]);
            }
            let c = raster::render_native(size, native, |ctx| device_options_on(true, ctx, Some(native)), device_screen, Some(&fonts), passes, |ctx| {
                egui::CentralPanel::default().frame(egui::Frame::none()).show(ctx, |ui| { app.plane_pane(ui, pane); });
            });
            let rgba: Vec<u8> = c.px.iter().flat_map(|p| [p[0], p[1], p[2], 255]).collect();
            std::fs::write(std::path::Path::new(&dir).join(format!("diff-{state}-{pct}.png")), util::png_rgba(c.w as u32, c.h as u32, &rgba)).unwrap();
            eprintln!("diff-{state}-{pct}: {:?}", app.insts[pane].view);
        }
    }
    dpi::set(96);
}
