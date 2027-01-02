//! The arrow keys' walk through a dialog's controls, and the controls of the frame it leaves out.

use super::*;

/// The loading dialog's progress bar and «Скасувати» are one span (neither has WS_GROUP): in a native
/// dialog of just those two, an arrow from the button moves the focus to the bar and the next arrow back.
#[test]
fn the_loading_dialogs_arrows_pass_between_the_bar_and_cancel() {
    let mut w = Win::new();
    let _tx = w.app.test_hold_loading();
    w.idle(3);
    w.key(egui::Key::Tab);
    let focused = |w: &Win| w.ctx.memory(|m| m.focused());
    let cancel = focused(&w);
    assert!(cancel.is_some(), "«Скасувати» has the focus");
    w.key(egui::Key::ArrowRight);
    let bar = focused(&w);
    assert!(bar.is_some() && bar != cancel, "→ moves the focus to the progress bar");
    w.key(egui::Key::ArrowUp);
    assert_eq!(focused(&w), cancel, "and back");
}

/// #357: the sheet's page «Вісь часу»: Enter («Додати») adds an axis of the fields below the selected channel and closes the
/// sheet, no formula channel is made; Esc adds nothing; a blank name keeps the sheet open. A record of discrete channels
/// only opens the sheet on this page, its other pages off; the `.set` gets no page's section from it.
#[test]
fn the_quick_sheets_time_axis_page_adds_an_axis() {
    use crate::app::ChanKey;
    use crate::timeaxis::AxisZero;
    let open = |analog: bool| {
        let mut w = Win::new();
        let d = w.app.active_doc_mut().unwrap();
        if analog {
            d.selection = [ChanKey::Analog(1)].into();
        } else {
            d.osc.analog.clear();
            d.chans.clear();
            d.recompute_signals();
            d.selection = [ChanKey::Digital(0)].into();
        }
        assert!(w.app.is_enabled(&app::Command::QuickAnalysis));
        w.app.dispatch(app::Command::QuickAnalysis);
        w.idle(3);
        w
    };
    let mut w = open(true);
    assert_eq!(w.app.analysis_tab, app::AnalysisTab::Formula);
    w.app.analysis_tab = app::AnalysisTab::TimeAxis;
    w.idle(2);
    assert_eq!((w.app.axis_page.name.as_str(), w.app.axis_page.below), ("Вісь часу", true));
    w.app.axis_page.name = "  ".into();
    w.idle(1);
    w.key(egui::Key::Enter);
    assert!(w.app.quick_open && w.app.docs[0].axes.is_empty());
    w.app.axis_page.name = "Друга вісь".into();
    w.app.axis_page.zero = AxisZero::Visor(0);
    w.idle(1);
    w.key(egui::Key::Enter);
    assert!(!w.app.quick_open);
    let d = w.app.active_doc().unwrap();
    assert_eq!(d.axes.iter().map(|a| (a.name.as_str(), a.unit, a.zero)).collect::<Vec<_>>(), [("Друга вісь", d.time_unit, AxisZero::Visor(0))]);
    assert_eq!(crate::lanes::lane_layout(d)[2].key, ChanKey::Axis(d.axes[0].id));
    assert_eq!((d.computed.len(), d.undo.len()), (0, 1));
    assert!(d.set.tree.section("FormulaEditorPage").is_none_or(|s| s.attrs.is_empty()));
    let mut w = open(true);
    w.app.analysis_tab = app::AnalysisTab::TimeAxis;
    w.idle(2);
    w.key(egui::Key::Escape);
    assert!(!w.app.quick_open && w.app.docs[0].axes.is_empty() && w.app.docs[0].undo.is_empty());
    let mut w = open(false);
    assert!(w.app.quick_open && w.app.analysis_tab == app::AnalysisTab::TimeAxis);
    // The other pages in the bar take no click.
    let sheet = w.ctx.memory(|m| m.area_rect(egui::Id::new("fv_quick_sheet"))).expect("the sheet");
    for y in (sheet.top() as i32 + 40..sheet.bottom() as i32 - 60).step_by(20) {
        w.click_at_once(Pos2::new(sheet.left() + 75.0, y as f32), egui::PointerButton::Primary);
        assert_eq!(w.app.analysis_tab, app::AnalysisTab::TimeAxis);
    }
    w.idle(1);
    w.key(egui::Key::Enter);
    let d = w.app.active_doc().unwrap();
    assert!(!w.app.quick_open && d.axes.len() == 1);
    assert_eq!(crate::lanes::lane_layout(d)[1].key, ChanKey::Axis(d.axes[0].id));
    assert!(crate::quick_ui::PAGE_KEYS.iter().all(|k| d.set.tree.section(k).is_none()));
}

/// The quick-analysis sheet's page list is the last member of the last span of a page: on the symmetrical,
/// zero-sequence and formula pages ↓ from the last control of that span moves the focus to the list and
/// the next arrow goes round; a lone «Відключити» passes the focus to the list and back (#239). The
/// list has no tab stop: Tab skips it.
#[test]
fn the_quick_sheets_page_list_ends_the_last_span_for_the_arrows() {
    use crate::dialogs::{focused_kind, GroupKind};
    let sheet = |tab: app::AnalysisTab| {
        let mut w = Win::new();
        w.app.dispatch(app::Command::QuickAnalysis);
        w.app.analysis_tab = tab;
        w.idle(4);
        w
    };
    let kind = |w: &Win| focused_kind(&w.ctx, "fv_quick_sheet");
    let tab_to = |w: &mut Win, want: GroupKind| {
        for _ in 0..40 {
            if kind(w) == Some(want) {
                return;
            }
            w.key(egui::Key::Tab);
        }
        panic!("no {want:?} reached by Tab");
    };
    // Zero sequence, both «Відключити» enabled: the check, the other check, the list, round to the first.
    let mut w = sheet(app::AnalysisTab::Zero);
    tab_to(&mut w, GroupKind::Check);
    let first = w.ctx.memory(|m| m.focused());
    w.key(egui::Key::ArrowDown);
    assert_eq!(kind(&w), Some(GroupKind::Check), "the second check");
    assert_ne!(w.ctx.memory(|m| m.focused()), first);
    w.key(egui::Key::ArrowDown);
    assert_eq!(kind(&w), Some(GroupKind::Bar), "↓ from the last check reaches the page list");
    w.key(egui::Key::ArrowDown);
    assert_eq!(w.ctx.memory(|m| m.focused()), first, "round to the first check");
    w.key(egui::Key::ArrowUp);
    assert_eq!(kind(&w), Some(GroupKind::Bar), "↑ from the first check goes round to the list");
    w.key(egui::Key::ArrowUp);
    assert_eq!(kind(&w), Some(GroupKind::Check), "↑ from the list");
    // The list takes no Tab.
    // Tab from the list starts at it: the first enabled sheet button; Shift+Tab: the page's last check.
    for back in [false, true] {
        let mut w = sheet(app::AnalysisTab::Zero);
        tab_to(&mut w, GroupKind::Check);
        w.key(egui::Key::ArrowDown);
        let last_check = w.ctx.memory(|m| m.focused());
        w.key(egui::Key::ArrowDown);
        assert_eq!(kind(&w), Some(GroupKind::Bar));
        w.held = if back { egui::Modifiers::SHIFT } else { egui::Modifiers::NONE };
        w.key(egui::Key::Tab);
        if back {
            assert_eq!(w.ctx.memory(|m| m.focused()), last_check, "Shift+Tab from the list reaches the page's last check");
        } else {
            assert_eq!(kind(&w), Some(GroupKind::Push), "Tab from the list reaches a sheet button");
        }
    }
    // Zero sequence with the voltage side off: the lone «Відключити» and the list pass the focus between them.
    let mut w = sheet(app::AnalysisTab::Zero);
    w.app.quick[crate::quick_ui::page_index(app::AnalysisTab::Zero).unwrap()].zero_u_off = true;
    w.idle(4);
    tab_to(&mut w, GroupKind::Check);
    let at = w.ctx.memory(|m| m.focused());
    let spans = crate::dialogs::arrow_spans(&w.ctx, "fv_quick_sheet");
    assert!(spans.iter().any(|s| s == &[GroupKind::Check, GroupKind::Bar]), "{spans:?}");
    w.key(egui::Key::ArrowDown);
    assert_eq!(kind(&w), Some(GroupKind::Bar), "↓ from the lone check");
    w.key(egui::Key::ArrowUp);
    assert_eq!(w.ctx.memory(|m| m.focused()), at, "↑ back to the check");
    w.key(egui::Key::ArrowUp);
    assert_eq!(kind(&w), Some(GroupKind::Bar), "↑ from the lone check reaches the list as well");
    // Symmetrical with its voltage «Відключити» disabled (the currents ones ticked): the same pair.
    let mut w = sheet(app::AnalysisTab::Symmetric);
    w.app.quick[crate::quick_ui::page_index(app::AnalysisTab::Symmetric).unwrap()].currents_off = true;
    w.idle(4);
    let spans = crate::dialogs::arrow_spans(&w.ctx, "fv_quick_sheet");
    assert!(spans.iter().any(|s| s == &[GroupKind::Check, GroupKind::Bar]), "{spans:?}");
    // The formula editor: ↓ from the last button reaches the list.
    let w = sheet(app::AnalysisTab::Formula);
    let spans = crate::dialogs::arrow_spans(&w.ctx, "fv_quick_sheet");
    assert!(spans.iter().any(|s| s.contains(&GroupKind::Bar) && s.contains(&GroupKind::Push) && s.len() > 2), "{spans:?}");
}

/// The phase-to-phase, differential and phase-impedance pages of the quick-analysis sheet: no check, radio or
/// push button shares a span with the page list, so the arrows never reach it (focus traces: the phase-to-phase
/// radios go on to the edit / stay, the differential ones stay, the phase-impedance page's two radios stay at the
/// ends of their pair; the combos and edits that end these pages' last spans keep the arrows) (#284).
#[test]
fn the_page_list_is_out_of_the_arrows_reach_on_the_combo_ended_pages() {
    use crate::dialogs::GroupKind;
    for tab in [app::AnalysisTab::PhasePhase, app::AnalysisTab::Phase, app::AnalysisTab::Differential] {
        let mut w = Win::new();
        w.app.dispatch(app::Command::QuickAnalysis);
        w.app.analysis_tab = tab;
        w.idle(4);
        let spans = crate::dialogs::arrow_spans(&w.ctx, "fv_quick_sheet");
        let with_bar: Vec<_> = spans.iter().filter(|s| s.contains(&GroupKind::Bar)).collect();
        assert_eq!(with_bar.len(), 1, "{tab:?}: {spans:?}");
        assert!(with_bar[0].iter().all(|k| matches!(k, GroupKind::Bar | GroupKind::Other)), "{tab:?}: the list's span holds a control the arrows leave from: {spans:?}");
    }
}

/// The same rule in the program's settings (the two time radios have the group box of the encodings after
/// them) and the finder (the folder text begins the span of «Вибрати» and the check box) (#308).
#[test]
fn the_arrows_stay_at_a_static_in_the_settings_and_the_finder() {
    use crate::dialogs::{focused_kind, GroupKind};
    let focus = |w: &Win| w.ctx.memory(|m| m.focused());
    let to = |w: &mut Win, title: &str, kind: GroupKind| {
        for _ in 0..40 {
            if focused_kind(&w.ctx, title) == Some(kind) {
                return;
            }
            w.key(egui::Key::Tab);
        }
        panic!("{kind:?} not reached by Tab");
    };
    let mut w = Win::new();
    w.app.slots.show_settings = true;
    w.idle(4);
    to(&mut w, &crate::i18n::tr("settings-title"), GroupKind::Radio);
    let utc = focus(&w);
    w.key(egui::Key::ArrowUp);
    assert_eq!(focus(&w), utc, "settings: ↑ from «Відображати в UTC» stays");
    w.key(egui::Key::ArrowDown);
    let local = focus(&w);
    assert_ne!(local, utc, "settings: ↓ reaches the second radio");
    w.key(egui::Key::ArrowDown);
    assert_eq!(focus(&w), local, "settings: ↓ from «Відображати місцевий час» stays");
    let mut w = Win::new();
    w.app.open_finder();
    w.idle(4);
    to(&mut w, "fv_finder", GroupKind::Check);
    let check = focus(&w);
    w.key(egui::Key::ArrowDown);
    assert_eq!(focus(&w), check, "finder: ↓ from the check box stays");
}

/// Where the dialog manager's arrows stop on the zero-sequence, phase-to-phase and differential pages (#308; focus
/// traces): a static (the label that begins a span, a group box inside it) is never the target, so ↓ from a
/// span's last button wraps to its label and stays, and ↑ from a radio whose predecessor is a group box stays.
#[test]
fn the_arrows_stay_where_the_next_stop_is_a_label_or_a_group_box() {
    use crate::dialogs::{focused_kind, GroupKind};
    let sheet = |tab: app::AnalysisTab| {
        let mut w = Win::new();
        w.app.dispatch(app::Command::QuickAnalysis);
        w.app.analysis_tab = tab;
        w.idle(4);
        w
    };
    let focus = |w: &Win| w.ctx.memory(|m| m.focused());
    let to = |w: &mut Win, kind: GroupKind| {
        for _ in 0..40 {
            if focused_kind(&w.ctx, "fv_quick_sheet") == Some(kind) {
                return;
            }
            w.key(egui::Key::Tab);
        }
        panic!("{kind:?} not reached by Tab");
    };
    // Phase-to-phase: ↓ from «Розрахувати Ib …» (the last of its span, which «Ic:» begins) stays, ↑ reaches the
    // combo box.
    let mut w = sheet(app::AnalysisTab::PhasePhase);
    to(&mut w, GroupKind::Check);
    let check = focus(&w);
    w.key(egui::Key::ArrowDown);
    assert_eq!(focus(&w), check, "phase-to-phase: ↓ from the check box stays");
    w.key(egui::Key::ArrowUp);
    assert_ne!(focus(&w), check, "phase-to-phase: ↑ reaches the combo box");
    // Phase-to-phase: ↑ from the first voltage radio (the group box before it) stays.
    let mut w = sheet(app::AnalysisTab::PhasePhase);
    to(&mut w, GroupKind::Radio);
    let radio = focus(&w);
    w.key(egui::Key::ArrowUp);
    assert_eq!(focus(&w), radio, "phase-to-phase: ↑ from the first radio stays");
    w.key(egui::Key::ArrowDown);
    assert_ne!(focus(&w), radio, "phase-to-phase: ↓ reaches the second radio");
    // Symmetrical: the same check box and voltage radios; phase impedances: the two radios of «Струм 3Io*».
    let mut w = sheet(app::AnalysisTab::Symmetric);
    to(&mut w, GroupKind::Check);
    let check = focus(&w);
    w.key(egui::Key::ArrowDown);
    assert_eq!(focus(&w), check, "symmetrical: ↓ from the check box stays");
    for tab in [app::AnalysisTab::Symmetric, app::AnalysisTab::Phase] {
        let mut w = sheet(tab);
        to(&mut w, GroupKind::Radio);
        let first = focus(&w);
        w.key(egui::Key::ArrowUp);
        assert_eq!(focus(&w), first, "{tab:?}: ↑ from the first radio stays");
        w.key(egui::Key::ArrowDown);
        let second = focus(&w);
        assert_ne!(second, first, "{tab:?}: ↓ reaches the second radio");
        w.key(egui::Key::ArrowDown);
        assert_eq!(focus(&w), second, "{tab:?}: ↓ from the second radio stays");
    }
    // Zero sequence: ↓ from the last radio of the span stays.
    let mut w = sheet(app::AnalysisTab::Zero);
    to(&mut w, GroupKind::Radio);
    w.key(egui::Key::ArrowDown);
    let last = focus(&w);
    w.key(egui::Key::ArrowDown);
    assert_eq!(focus(&w), last, "zero sequence: ↓ from the last radio stays");
    // Zero sequence, the labels grey with their combo boxes and the dialog manager skips a disabled one. The 3Uo
    // span begins at «Uc:»: with 3Uo «Виміряна» and 3Io «Розрахований» («Uc:» and both combo boxes disabled) ↓
    // from «Виміряна» wraps past them to the first radio; with 3Io «Виміряний» it
    // reaches the 3Io combo box. The 3Io span ends at the group box «Напруга 3Uo»: with 3Io «Виміряний»
    // («Ic:» disabled) ↓ from that radio stays.
    let q = crate::quick_ui::page_index(app::AnalysisTab::Zero).unwrap();
    let radio_in_span_of = |w: &mut Win, n: usize| {
        for _ in 0..40 {
            let span = crate::dialogs::focused_span(&w.ctx, "fv_quick_sheet");
            if span.iter().filter(|k| **k == GroupKind::Radio).count() == n && focused_kind(&w.ctx, "fv_quick_sheet") == Some(GroupKind::Radio) {
                return focus(w);
            }
            w.key(egui::Key::Tab);
        }
        panic!("no radio in a span of {n}");
    };
    for (i3o, what) in [(1u8, "wraps to the first radio"), (2u8, "reaches the 3Io combo box")] {
        let mut w = sheet(app::AnalysisTab::Zero);
        w.app.quick[q].zero_u = 3;
        w.app.quick[q].zero_i = i3o;
        w.idle(4);
        let measured = radio_in_span_of(&mut w, 3);
        w.key(egui::Key::ArrowDown);
        assert_ne!(focus(&w), measured, "zero sequence ({i3o}): ↓ from the last 3Uo radio {what}");
        let kind = focused_kind(&w.ctx, "fv_quick_sheet");
        assert_eq!(kind, Some(if i3o == 1 { GroupKind::Radio } else { GroupKind::Other }), "zero sequence ({i3o}): {what}");
    }
    let mut w = sheet(app::AnalysisTab::Zero);
    w.app.quick[q].zero_i = 2;
    w.idle(4);
    let last = radio_in_span_of(&mut w, 2);
    w.key(egui::Key::ArrowDown);
    assert_eq!(focus(&w), last, "zero sequence: ↓ from the 3Io «Виміряний» stays with «Ic:» disabled");
    assert_eq!(w.app.quick[q].zero_i, 2);
    // Differential: the reduction radios: ↑ walks to the first and stays there, ↓ goes on to the buttons.
    let mut w = sheet(app::AnalysisTab::Differential);
    to(&mut w, GroupKind::Radio);
    for _ in 0..6 {
        w.key(egui::Key::ArrowUp);
    }
    let first = focus(&w);
    assert_eq!(focused_kind(&w.ctx, "fv_quick_sheet"), Some(GroupKind::Radio), "differential: still on a radio");
    w.key(egui::Key::ArrowUp);
    assert_eq!(focus(&w), first, "differential: ↑ from the first radio stays");
    for _ in 0..8 {
        w.key(egui::Key::ArrowDown);
    }
    let end = focus(&w);
    w.key(egui::Key::ArrowDown);
    assert_eq!(focus(&w), end, "differential: ↓ from the span's last button stays");
    assert_ne!(end, first, "differential: the walk left the radios");
}

/// The phase-impedance page's arrow walk as Windows' dialog manager walks it (#284): from the first stop
/// (the «Ia» combo) Tab goes to «Ib», «Ic», then the checked radio; ↓ reaches the second radio and stays, ↑ goes
/// back and stays at the first radio (the box before it is no stop); Tab on goes to the first edit, which keeps ↑
/// and ↓.
#[test]
fn the_phase_impedance_pages_arrow_walk_stops_at_the_ends() {
    use crate::dialogs::{focused_kind, GroupKind};
    let mut w = Win::new();
    w.app.dispatch(app::Command::QuickAnalysis);
    w.app.analysis_tab = app::AnalysisTab::Phase;
    w.idle(4);
    let at = |w: &Win| w.ctx.memory(|m| m.focused());
    let combo = at(&w);
    // No egui focus until the first key (Windows' dialog manager would start on the «Ia» combo); three Tabs end on the
    // checked radio either way.
    assert_eq!(combo, None);
    let mut kinds = Vec::new();
    for _ in 0..3 {
        w.key(egui::Key::Tab);
        kinds.push(focused_kind(&w.ctx, "fv_quick_sheet"));
    }
    assert_eq!(kinds, [Some(GroupKind::Other), Some(GroupKind::Other), Some(GroupKind::Radio)], "two combos, then the radio");
    let radio1 = at(&w);
    assert_eq!(focused_kind(&w.ctx, "fv_quick_sheet"), Some(GroupKind::Radio), "the third Tab: the checked radio");
    w.key(egui::Key::ArrowDown);
    let radio2 = at(&w);
    assert_ne!(radio2, radio1, "↓ reaches the second radio");
    assert_eq!(focused_kind(&w.ctx, "fv_quick_sheet"), Some(GroupKind::Radio), "the second stop is a radio");
    w.key(egui::Key::ArrowDown);
    assert_eq!(at(&w), radio2, "↓ from the last stays");
    w.key(egui::Key::ArrowUp);
    assert_eq!(at(&w), radio1, "↑ goes back");
    w.key(egui::Key::ArrowUp);
    assert_eq!(at(&w), radio1, "↑ from the first stays");
    w.key(egui::Key::Tab);
    let edit = at(&w);
    assert!(edit != radio1 && edit != radio2);
    assert_eq!(focused_kind(&w.ctx, "fv_quick_sheet"), Some(GroupKind::Other), "the stop after the radios is an edit");
    for k in [egui::Key::ArrowDown, egui::Key::ArrowDown, egui::Key::ArrowUp, egui::Key::ArrowUp] {
        w.key(k);
        assert_eq!(at(&w), edit, "an edit keeps the arrows' focus ({k:?})");
    }
}

/// The formula page: ↓ from the page list reaches the property sheet's tab control, which
/// keeps the arrows (↑ / ↓ stay) and is the end of the Tab order (Tab -> the page's first control,
/// Shift+Tab -> the last sheet button), and ← / → on it switch the page with the focus staying on it;
/// the other pages have no such control after the list (#273, focus traces).
#[test]
fn the_formula_pages_tab_control_follows_the_page_list_in_the_arrow_walk() {
    use crate::dialogs::{focused_kind, GroupKind};
    let sheet = |tab: app::AnalysisTab| {
        let mut w = Win::new();
        w.app.dispatch(app::Command::QuickAnalysis);
        w.app.analysis_tab = tab;
        w.idle(4);
        w
    };
    let kind = |w: &Win| focused_kind(&w.ctx, "fv_quick_sheet");
    // The ring's first and last stops, by Shift+Tab (from the initial focus: the last) and Tab after it (the first).
    let (last_stop, first_stop) = {
        let mut w = sheet(app::AnalysisTab::Formula);
        w.held = egui::Modifiers::SHIFT;
        w.key(egui::Key::Tab);
        let last = w.ctx.memory(|m| m.focused());
        w.held = egui::Modifiers::NONE;
        w.key(egui::Key::Tab);
        (last, w.ctx.memory(|m| m.focused()))
    };
    assert_ne!(last_stop, first_stop);
    let to_tab_control = || {
        let mut w = sheet(app::AnalysisTab::Formula);
        for _ in 0..40 {
            if kind(&w) == Some(GroupKind::Push) {
                break;
            }
            w.key(egui::Key::Tab);
        }
        assert_eq!(kind(&w), Some(GroupKind::Push), "a button of the page reached by Tab");
        // The page's seven buttons, then the list, then the tab control.
        for _ in 0..6 {
            w.key(egui::Key::ArrowDown);
        }
        w.key(egui::Key::ArrowDown);
        assert_eq!(kind(&w), Some(GroupKind::Bar), "↓ from «Видалити все» reaches the page list");
        w.key(egui::Key::ArrowDown);
        assert_eq!(kind(&w), Some(GroupKind::Other), "↓ from the list reaches the tab control");
        let ctl = w.ctx.memory(|m| m.focused());
        for key in [egui::Key::ArrowDown, egui::Key::ArrowUp, egui::Key::ArrowDown] {
            w.key(key);
            assert_eq!(w.ctx.memory(|m| m.focused()), ctl, "the tab control keeps the arrows");
        }
        (w, ctl)
    };
    for back in [true, false] {
        let (mut w, ctl) = to_tab_control();
        w.held = if back { egui::Modifiers::SHIFT } else { egui::Modifiers::NONE };
        w.key(egui::Key::Tab);
        let want = if back { last_stop } else { first_stop };
        assert_eq!(w.ctx.memory(|m| m.focused()), want, "{} from the tab control reaches the ring's {} stop", if back { "Shift+Tab" } else { "Tab" }, if back { "last" } else { "first" });
        assert_ne!(want, ctl);
    }
    // ← / → on it switch to the previous / next page and the focus stays on it; the ends stay.
    let (mut w, ctl) = to_tab_control();
    for (key, want) in [
        (egui::Key::ArrowLeft, app::AnalysisTab::Differential),
        (egui::Key::ArrowLeft, app::AnalysisTab::Phase),
        (egui::Key::ArrowRight, app::AnalysisTab::Differential),
        (egui::Key::ArrowRight, app::AnalysisTab::Formula),
        (egui::Key::ArrowRight, app::AnalysisTab::TimeAxis),
        (egui::Key::ArrowRight, app::AnalysisTab::TimeAxis),
        (egui::Key::ArrowLeft, app::AnalysisTab::Formula),
    ] {
        w.key(key);
        assert_eq!(w.app.analysis_tab, want, "{key:?}");
        assert_eq!(w.ctx.memory(|m| m.focused()), ctl, "{key:?}: the focus stays on the tab control");
    }
    w.key(egui::Key::ArrowLeft);
    assert_eq!(w.app.analysis_tab, app::AnalysisTab::Differential);
    w.key(egui::Key::ArrowDown);
    assert_eq!(w.ctx.memory(|m| m.focused()), ctl, "↓ stays on another page too");
    // Tab leaves it for the new page's first stop: the first stop of a fresh sheet on that page.
    let first_of_page = {
        let mut f = sheet(app::AnalysisTab::Differential);
        f.held = egui::Modifiers::SHIFT;
        f.key(egui::Key::Tab);
        f.held = egui::Modifiers::NONE;
        f.key(egui::Key::Tab);
        f.ctx.memory(|m| m.focused())
    };
    w.key(egui::Key::Tab);
    assert_eq!(w.ctx.memory(|m| m.focused()), first_of_page, "Tab leaves it for the new page's first control");
    assert_ne!(first_of_page, ctl);
    // ← on the first page stays there, the focus on the control.
    let (mut w, ctl) = to_tab_control();
    for _ in 0..5 {
        w.key(egui::Key::ArrowLeft);
    }
    assert_eq!(w.app.analysis_tab, app::AnalysisTab::Symmetric);
    w.key(egui::Key::ArrowLeft);
    assert_eq!(w.app.analysis_tab, app::AnalysisTab::Symmetric, "← on the first page stays");
    assert_eq!(w.ctx.memory(|m| m.focused()), ctl);
    // ↑ from the tab control's neighbour: the list goes back to «Видалити все»; other pages end at the list.
    for tab in [app::AnalysisTab::Symmetric, app::AnalysisTab::Zero, app::AnalysisTab::PhasePhase, app::AnalysisTab::Phase, app::AnalysisTab::Differential] {
        let w = sheet(tab);
        let spans = crate::dialogs::arrow_spans(&w.ctx, "fv_quick_sheet");
        assert!(spans.iter().all(|s| s.last() != Some(&GroupKind::Other) || !s.contains(&GroupKind::Bar)), "{tab:?}: {spans:?}");
    }
}

/// The ratios dialog: the buttons have no WS_GROUP, so with the
/// list before them they make one span: ↑ from «ОК» focuses the list,
/// not «Скасувати» (#25).
#[test]
fn the_buttons_of_a_dialog_share_a_span_with_the_control_before_them() {
    let mut w = Win::new();
    w.app.dispatch(app::Command::Coefficients);
    w.idle(4);
    let focused = |w: &Win| w.ctx.memory(|m| m.focused());
    let list = focused(&w);
    w.key(egui::Key::Tab);
    w.idle(2);
    let ok = focused(&w);
    w.key(egui::Key::Tab);
    w.idle(2);
    let cancel = focused(&w);
    assert!(ok.is_some() && cancel.is_some() && ok != cancel);
    w.key(egui::Key::Tab);
    w.idle(2);
    w.key(egui::Key::Tab);
    w.idle(2);
    assert_eq!(focused(&w), ok, "round the ring to ОК");
    w.key(egui::Key::ArrowUp);
    w.idle(2);
    let up = focused(&w);
    assert_ne!(up, cancel, "not round to «Скасувати»");
    assert_ne!(up, ok);
    assert!(up.is_some() && (up == list || list.is_none()), "the list: {up:?} {list:?}");
}

/// The arrows' spans of the template's WS_GROUPs that mix kinds (the
/// dialog manager walks a span over every control in it: the zero-sequence page, the ratios dialog).
/// Each dialog family: print, the quick-analysis pages, the finder, the pair dialog and
/// the program settings (#25).
#[test]
fn the_templates_mixed_spans_are_one_span_for_the_arrows() {
    use crate::dialogs::{arrow_spans, GroupKind::{Bar, Check, Other, Push, Radio}};
    let has = |w: &Win, title: &str, span: &[crate::dialogs::GroupKind]| {
        let spans = arrow_spans(&w.ctx, title);
        assert!(spans.iter().any(|s| s == span), "{title}: no span {span:?} in {spans:?}");
    };
    // «Друк» (ours: Linux, macOS): [«Попередній перегляд»] [OK, «Скасувати», five check boxes]; with no printer
    // installed OK is greyed and a greyed control is no stop of the span (the host's own printers never matter:
    // `spool::stub`).
    #[cfg(not(windows))]
    {
        let mut w = Win::new();
        w.app.dispatch(app::Command::Print);
        w.idle(4);
        has(&w, &crate::i18n::tr("print-title"), &[Push, Push, Check, Check, Check, Check, Check]);
        let mut w = Win::new();
        spool::stub::with_printers(&[], || w.app.dispatch(app::Command::Print));
        w.idle(4);
        has(&w, &crate::i18n::tr("print-title"), &[Push, Check, Check, Check, Check, Check]);
    }
    // The quick-analysis pages.
    let page = |tab: app::AnalysisTab| {
        let mut w = Win::new();
        w.app.dispatch(app::Command::QuickAnalysis);
        w.app.analysis_tab = tab;
        w.idle(4);
        w
    };
    let w = page(app::AnalysisTab::Formula);
    has(&w, "fv_quick_sheet", &[Other, Push, Push, Push, Push, Push, Push, Push, Bar, Other]);
    let w = page(app::AnalysisTab::Symmetric);
    has(&w, "fv_quick_sheet", &[Other, Check]);
    let w = page(app::AnalysisTab::PhasePhase);
    has(&w, "fv_quick_sheet", &[Other, Check]);
    has(&w, "fv_quick_sheet", &[Radio, Radio, Other, Other, Other, Other]);
    // Zero sequence: «Ic» with the 3Io radios; the two «Відключити» one span.
    let w = page(app::AnalysisTab::Zero);
    has(&w, "fv_quick_sheet", &[Other, Radio, Radio]);
    has(&w, "fv_quick_sheet", &[Check, Check, Bar]);
    // A disabled control takes up the span flag meant for it: with the
    // voltages off the sheet's buttons stay their own span (review).
    let mut w = page(app::AnalysisTab::Zero);
    w.app.quick[crate::quick_ui::page_index(app::AnalysisTab::Zero).unwrap()].zero_u_off = true;
    w.idle(4);
    let spans = arrow_spans(&w.ctx, "fv_quick_sheet");
    let with_push: Vec<_> = spans.iter().filter(|s| s.contains(&Push)).collect();
    assert_eq!(with_push, vec![&vec![Push, Push]], "{spans:?}");
    // The disabled «Відключити» keeps its place in the span: the other one
    // stands alone and ↑ on it changes nothing (as Windows' dialog manager does).
    let mut w = page(app::AnalysisTab::Zero);
    let q = crate::quick_ui::page_index(app::AnalysisTab::Zero).unwrap();
    w.app.quick[q].zero_u_off = true;
    w.idle(4);
    let spans = arrow_spans(&w.ctx, "fv_quick_sheet");
    let with_check: Vec<_> = spans.iter().filter(|s| s.contains(&Check)).collect();
    assert_eq!(with_check, vec![&vec![Check, Bar]], "{spans:?}");
    let before = w.app.quick[q].zero_i;
    // Ia, Ib, Ic, «Розрахований», then the 3Io «Відключити» (the voltage side is off).
    for _ in 0..4 {
        w.key(egui::Key::Tab);
    }
    w.key(egui::Key::ArrowUp);
    w.key(egui::Key::ArrowDown);
    assert_eq!(w.app.quick[q].zero_i, before, "no arrow reached the 3Io radios");
    // A disabled combo box keeps its place too: with 3Uo «Розрахована з Uни,
    // Uик» (Ua–Uc off) the voltage radios stay a span of their own, and ↓ on
    // the 3Io radio does not reach them.
    let mut w = page(app::AnalysisTab::Zero);
    w.app.quick[q].zero_u = 2;
    w.app.quick[q].zero_i = 2;
    w.idle(4);
    // (The 3Io combo box, enabled with the measured current, ends that span.)
    has(&w, "fv_quick_sheet", &[Radio, Radio]);
    has(&w, "fv_quick_sheet", &[Radio, Radio, Radio, Other]);
    w.key(egui::Key::ArrowDown);
    w.key(egui::Key::ArrowDown);
    assert_eq!(w.app.quick[q].zero_u, 2, "no arrow reached the voltage radios");
    // «Додати нову формулу»: the tree, the name edit and «Скасувати» are one span (OK is off).
    let mut w = page(app::AnalysisTab::Formula);
    w.app.open_formula_dlg();
    w.idle(4);
    has(&w, "fv_add_formula", &[Other, Other, Push, Push]);
    let w = page(app::AnalysisTab::Phase);
    has(&w, "fv_quick_sheet", &[Other, Radio, Radio]);
    let w = page(app::AnalysisTab::Differential);
    // «<<» is disabled on the first arm.
    has(&w, "fv_quick_sheet", &[Other, Radio, Radio, Radio, Radio, Push]);
    // The finder.
    let mut w = Win::new();
    w.app.open_finder();
    w.idle(4);
    has(&w, "fv_finder", &[Push, Push, Push, Other, Other, Other, Other]);
    has(&w, "fv_finder", &[Push, Other, Check]);
    // The pair dialog.
    let mut w = Win::new();
    let names: Vec<String> = vec!["A".into(), "B".into()];
    w.app.diag.pair_dlg = Some(crate::diagram_ui::PairDialog { pane: PaneId::DIFFERENTIAL, diff: true, pairs: Vec::new(), a: Some(names[0].clone()), b: Some(names[1].clone()), sel: None, list_focus: false });
    w.idle(4);
    has(&w, &crate::i18n::tr("pair-title-diff"), &[Push, Push, Other, Other, Push, Other]);
    // («Видалити» is disabled with no row selected.)
    // The program's settings: the folder link and «...».
    let mut w = Win::new();
    w.app.slots.show_settings = true;
    w.idle(4);
    // (No folder set: no link, «...» alone; with a folder the link joins it.)
    has(&w, &crate::i18n::tr("settings-title"), &[Push, Push]);
    has(&w, &crate::i18n::tr("settings-title"), &[Push]);
}

/// Every dialog's arrow spans are its template's WS_GROUP spans (#183): a
/// span runs from a control with WS_GROUP to the next, whatever the kinds
/// (labels and group boxes only mark where one starts; the dialog manager
/// walks the controls left in it, a disabled one kept in its place:
/// lower case below). The list per dialog is the template's spans that hold
/// a push button, a radio or a check box (P, R, C; O is any other control),
/// read from the 100 templates, so a span no heuristic of kinds can give
/// (the symmetrical page's two «Відключити», the differential page's «Kгальм:» after the radios) is checked too;
/// the print dialog's «Властивості...» with «Параметри сторінки» is only annotated (the kinds
/// already join them). The loading dialog has its own test.
#[test]
fn every_dialogs_arrow_spans_follow_its_template() {
    use crate::dialogs::{arrow_spans_all, GroupKind};
    let spans = |w: &Win, t: &str| -> Vec<String> {
        arrow_spans_all(&w.ctx, t)
            .iter()
            .map(|s| {
                s.iter()
                    .map(|(k, on)| {
                        let c = match k {
                            GroupKind::Push => 'P',
                            GroupKind::Radio => 'R',
                            GroupKind::Check => 'C',
                            GroupKind::Bar => 'B',
                            GroupKind::Other => 'O',
                            GroupKind::Static => 'S',
                        };
                        if *on { c } else { c.to_ascii_lowercase() }
                    })
                    .collect::<String>()
            })
            .filter(|s| s.chars().any(|c| "PRCprc".contains(c)))
            .collect()
    };
    let check = |w: &Win, t: &str, want: &[&str]| assert_eq!(spans(w, t), want, "{t}");
    // «Друк» (ours: Linux, macOS): «Властивості...» (greyed: no driver dialog under CUPS) with «Параметри
    // сторінки»; the «Друкувати в масштабі 100 %» check (#395, its own span); the preview alone; OK, «Скасувати»
    // and the five checks.
    #[cfg(not(windows))]
    {
        let mut w = Win::new();
        w.app.dispatch(app::Command::Print);
        w.idle(4);
        let kinds: Vec<String> = spans(&w, &crate::i18n::tr("print-title")).iter().map(|s| s.to_ascii_uppercase()).collect();
        assert_eq!(kinds, ["PP", "C", "P", "PPCCCCC"], "print");
    }
    // The ratios and comment dialogs.
    let mut w = Win::new();
    w.app.dispatch(app::Command::Coefficients);
    w.idle(4);
    check(&w, &crate::i18n::tr("ratios-title"), &["OPP"]);
    let mut w = Win::new();
    w.app.slots.comment_edit = Some(crate::comments::CommentEdit { idx: 0, text: "x".into() });
    w.idle(4);
    check(&w, &crate::i18n::tr("comment-title"), &["OPP"]);
    // The finder, the settings (no folder: no link), the pair dialog.
    let mut w = Win::new();
    w.app.open_finder();
    w.idle(4);
    check(&w, "fv_finder", &["PPPOOOO", "POC"]);
    let mut w = Win::new();
    w.app.slots.show_settings = true;
    w.idle(4);
    check(&w, &crate::i18n::tr("settings-title"), &["PP", "P", "RR", "RRRR"]);
    let mut w = Win::new();
    let names: Vec<String> = vec!["A".into(), "B".into()];
    w.app.diag.pair_dlg = Some(crate::diagram_ui::PairDialog { pane: PaneId::DIFFERENTIAL, diff: true, pairs: Vec::new(), a: Some(names[0].clone()), b: Some(names[1].clone()), sel: None, list_focus: false });
    w.idle(4);
    check(&w, &crate::i18n::tr("pair-title-diff"), &["PPOOPOp"]);
    // The quick-analysis pages, the formula editor (each with the sheet's own buttons) and «Додати нову формулу».
    let page = |tab: app::AnalysisTab| {
        let mut w = Win::new();
        w.app.dispatch(app::Command::QuickAnalysis);
        w.app.analysis_tab = tab;
        w.idle(4);
        w
    };
    check(&page(app::AnalysisTab::Symmetric), "fv_quick_sheet", &["OC", "RR", "CCB", "PP"]);
    check(&page(app::AnalysisTab::Zero), "fv_quick_sheet", &["ORR", "ORRRo", "CCB", "PP"]);
    check(&page(app::AnalysisTab::PhasePhase), "fv_quick_sheet", &["OC", "RROOOO", "PP"]);
    check(&page(app::AnalysisTab::Phase), "fv_quick_sheet", &["ORR", "PP"]);
    check(&page(app::AnalysisTab::Differential), "fv_quick_sheet", &["ORRRRPp", "RRRO", "RRR", "cB", "PP"]);
    let mut w = page(app::AnalysisTab::Formula);
    check(&w, "fv_quick_sheet", &["OPPPPPPPBO", "PP"]);
    w.app.open_formula_dlg();
    w.idle(4);
    check(&w, "fv_add_formula", &["OOPP"]);
}

/// A bar is no dialog (Tab goes nowhere in it, a push button outside a
/// dialog takes no arrow): a frame control holding the
/// focus keeps Tab and the arrows from walking egui's focus on to another
/// widget, which Space would then press (#145, review).
#[test]
fn tab_and_arrows_do_not_walk_the_frames_controls() {
    use app::ChanKey;
    use egui::PointerButton::Primary;
    let setup = || {
        let mut w = Win::new();
        w.app.active_doc_mut().unwrap().selection.insert(ChanKey::Analog(0));
        w.app.copy_channels_for_merge();
        w.app.paste_channels_for_merge();
        w.idle(3);
        w
    };
    let status = |w: &Win| w.app.merge.as_ref().map(|m| m.status.clone());
    // The method combo, then Tab, Space: nothing is pressed; Tab twice too.
    for tabs in [1, 2] {
        let mut w = setup();
        let combo = w.app.geo.focus_other[0];
        w.press(Primary, combo.center(), combo.center());
        w.key(egui::Key::Escape);
        for _ in 0..tabs {
            w.key(egui::Key::Tab);
        }
        w.key(egui::Key::Space);
        assert_eq!(status(&w), Some(String::new()), "{tabs} Tab: «Синхронізація» not pressed, the bar stays");
    }
    // «Синхронізація» focused: →, ↓ and Tab move nothing, Space does not merge.
    for key in [egui::Key::ArrowRight, egui::Key::ArrowDown, egui::Key::Tab] {
        let mut w = setup();
        let sync = w.app.geo.focus_other[1];
        w.press(Primary, sync.center(), sync.center() + Vec2::new(0.0, 200.0));
        let focus = w.ctx.memory(|m| m.focused());
        assert!(focus.is_some());
        w.key(key);
        assert_eq!(w.ctx.memory(|m| m.focused()), focus, "{key:?}");
    }
    let mut w = setup();
    let sync = w.app.geo.focus_other[1];
    w.press(Primary, sync.center(), sync.center() + Vec2::new(0.0, 200.0));
    w.key(egui::Key::ArrowRight);
    w.key(egui::Key::Space);
    assert!(w.app.merge.is_some(), "→ then Space does not reach «Об’єднати»");
    // The tab list's ▾: Tab leaves the focus where it is.
    let mut w = Win::new();
    let strip = w.app.geo.mdi_strips[0];
    let list = Pos2::new(strip.right() - 10.0, strip.center().y);
    w.press(Primary, list, list);
    w.key(egui::Key::Escape);
    let focus = w.ctx.memory(|m| m.focused());
    assert!(focus.is_some());
    w.key(egui::Key::Tab);
    assert_eq!(w.ctx.memory(|m| m.focused()), focus, "Tab on ▾");
}

/// The ▾ list is a popup menu: opened by Space, the arrows walk it
/// and Enter picks the row, which comes forward (#145, review).
#[test]
fn the_tab_lists_popup_is_walked_by_the_arrows() {
    use egui::PointerButton::Primary;
    let mut w = Win::new();
    w.app.dispatch(app::Command::Demo);
    w.idle(3);
    assert_eq!(w.app.active, Some(1));
    let strip = w.app.geo.mdi_strips[0];
    let list = Pos2::new(strip.right() - 10.0, strip.center().y);
    w.press(Primary, list, list);
    w.key(egui::Key::Escape);
    w.key(egui::Key::Space);
    assert!(w.app.mdi.doc_list_open);
    // One row is hot: the pointer's when it moved last, the keys' after a key.
    let bars = |w: &Win| -> Vec<f32> {
        let of = |c: &egui::epaint::ClippedShape| if let egui::Shape::Rect(r) = &c.shape { (r.fill == theme::SUNKEN && r.rect.height() == popmenu::row_pitch()).then(|| r.rect.center().y) } else { None };
        w.shapes.iter().filter_map(of).collect()
    };
    w.idle(1);
    let rows: Vec<Pos2> = w.shapes.iter().filter_map(|c| if let egui::Shape::Text(t) = &c.shape { (t.pos.y > strip.bottom() && w.app.docs.iter().any(|d| d.title() == t.galley.text())).then(|| t.pos + t.galley.size() / 2.0) } else { None }).collect();
    let [_, second] = rows[..] else { panic!("two rows: {rows:?}") };
    w.run(vec![egui::Event::PointerMoved(second)]);
    w.idle(1);
    let under = bars(&w);
    assert!(under.len() == 1 && (under[0] - second.y).abs() < popmenu::row_pitch(), "{under:?}");
    w.key(egui::Key::ArrowDown);
    w.idle(1);
    let first = bars(&w);
    assert!(first.len() == 1 && first[0] < under[0], "{first:?}, was {under:?}");
    // From the pointer's row, which is the first now.
    w.run(vec![egui::Event::PointerMoved(Pos2::new(second.x, first[0]))]);
    w.idle(1);
    w.key(egui::Key::ArrowDown);
    w.idle(1);
    assert_eq!(bars(&w), under);
    w.key(egui::Key::ArrowDown);
    w.idle(1);
    w.key(egui::Key::Enter);
    w.idle(2);
    assert!(!w.app.mdi.doc_list_open, "Enter picked and closed it");
    assert_eq!(w.app.active, Some(0), "the first row (by title) is forward");
}
