//! The tests of the dialog window, the dialog manager and the controls.

use super::controls::*;
use super::dialog::*;
use crate::theme::TEXT;
use crate::i18n::tr;
use eframe::egui::{self, Color32, Pos2, Rect, Vec2};

#[cfg(test)]
mod combo_tests {
    use super::*;

    /// #433: a dialog calling for attention draws its caption grey and active by turns, 70 ms each, four times
    /// grey, then stays active; nothing changes without the call.
    #[test]
    fn a_dialog_calling_for_attention_greys_its_caption_by_turns() {
        assert_eq!(attention_dim(0.0), Some(true));
        assert_eq!(attention_dim(0.069), Some(true));
        assert_eq!(attention_dim(0.071), Some(false));
        assert_eq!(attention_dim(0.141), Some(true));
        assert_eq!(attention_dim(0.535), Some(false), "the fourth active turn");
        assert_eq!(attention_dim(0.561), None, "over after 4 × 2 × 70 ms");
        assert_eq!(attention_dim(-0.01), None);
        let ctx = egui::Context::default();
        let caption = |t: f64, call: bool| {
            let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0))), time: Some(t), ..Default::default() };
            let out = ctx.run(raw, |ctx| {
                if call {
                    call_attention(ctx);
                }
                dlg(ctx, "Тест").margin(0.0).show(ctx, |ui| {
                    ui.allocate_exact_size(Vec2::new(200.0, 100.0), egui::Sense::hover());
                });
            });
            let ink = out.shapes.iter().find_map(|c| match &c.shape {
                egui::Shape::Text(s) if s.galley.text() == "Тест" => s.galley.job.sections.first().map(|x| x.format.color),
                _ => None,
            });
            (ink.expect("the caption's title"), out.viewport_output.get(&egui::ViewportId::ROOT).map(|v| v.repaint_delay))
        };
        // (egui's first passes of a new window size it unseen.)
        let warm = |k: u32| {
            let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0))), time: Some(0.1 * f64::from(k)), ..Default::default() };
            let _ = ctx.run(raw, |ctx| {
                dlg(ctx, "Тест").margin(0.0).show(ctx, |ui| {
                    ui.allocate_exact_size(Vec2::new(200.0, 100.0), egui::Sense::hover());
                });
            });
        };
        for k in 0..3 {
            warm(k);
        }
        assert_eq!(caption(0.5, false).0, TEXT, "active without the call");
        assert_eq!(caption(1.0, true).0, off_ink(), "grey at once");
        assert_eq!(caption(1.03, false).0, off_ink());
        assert_eq!(caption(1.1, false).0, TEXT);
        // The next turn is asked for by the attention itself (the call's own repaint is used up by now).
        let (ink, delay) = caption(1.15, false);
        assert_eq!(ink, off_ink());
        assert!(delay.is_some_and(|d| d > std::time::Duration::ZERO && d <= std::time::Duration::from_millis(60)), "the next turn asked for: {delay:?}");
        let (ink, delay) = caption(1.6, false);
        assert_eq!(ink, TEXT, "over");
        assert_eq!(delay, Some(std::time::Duration::MAX), "over: nothing more asked for");
    }

    /// A dialog moves by its caption only: a drag on the caption moves it
    /// by the drag, a press and drag on its body does not.
    #[test]
    fn dialog_moves_by_its_caption() {
        let ctx = egui::Context::default();
        let mut t = 0.0;
        let mut frame = |events: Vec<egui::Event>| {
            t += 0.05;
            let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0))), time: Some(t), events, ..Default::default() };
            let _ = ctx.run(raw, |ctx| {
                dlg(ctx, "Тест").margin(0.0).show(ctx, |ui| {
                    ui.allocate_exact_size(Vec2::new(200.0, 100.0), egui::Sense::hover());
                });
            });
        };
        for _ in 0..4 {
            frame(vec![]);
        }
        let rect = || ctx.memory(|m| m.area_rect(egui::Id::new("Тест"))).unwrap();
        let r0 = rect();
        let drag = |from: Pos2, by: Vec2| {
            let b = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
            vec![vec![egui::Event::PointerMoved(from)], vec![b(from, true)], vec![egui::Event::PointerMoved(from + by * 0.5)], vec![egui::Event::PointerMoved(from + by)], vec![b(from + by, false)], vec![]]
        };
        for evs in drag(r0.center() + Vec2::new(0.0, 20.0), Vec2::new(40.0, 30.0)) {
            frame(evs);
        }
        assert_eq!(rect().min, r0.min, "the body does not drag the window");
        for evs in drag(Pos2::new(r0.left() + 30.0, r0.top() + 12.0), Vec2::new(40.0, 30.0)) {
            frame(evs);
        }
        assert_eq!(rect().min, r0.min + Vec2::new(40.0, 30.0));
    }

    /// A click opens the list under the combo; a click on an item picks it
    /// and closes the list.
    #[test]
    fn drop_down_list_opens_and_picks() {
        let ctx = egui::Context::default();
        let items = vec!["866 MS-DOS".to_string(), "Windows-1251".to_string()];
        let r = Rect::from_min_size(Pos2::new(100.0, 100.0), Vec2::new(120.0, combo_h()));
        let mut picked = None;
        let mut t = 0.0;
        let mut frame = |events: Vec<egui::Event>, picked: &mut Option<usize>| {
            t += 0.05;
            let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0))), time: Some(t), events, ..Default::default() };
            let _ = ctx.run(raw, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    if let Some(k) = win_combo_list(ui, r, egui::Id::new("cp"), &items, 1, true) {
                        *picked = Some(k);
                    }
                });
            });
        };
        let click = |pos: Pos2| {
            let ev = |pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
            vec![vec![egui::Event::PointerMoved(pos)], vec![ev(true)], vec![ev(false)]]
        };
        frame(vec![], &mut picked);
        for evs in click(r.center()) {
            frame(evs, &mut picked);
        }
        frame(vec![], &mut picked);
        // Item 0: the list's first 13 px row under the combo.
        for evs in click(Pos2::new(r.left() + 20.0, r.bottom() + 1.0 + 6.0)) {
            frame(evs, &mut picked);
        }
        assert_eq!(picked, Some(0));
        frame(vec![], &mut picked);
        assert_eq!(ctx.data(|d| d.get_temp::<bool>(egui::Id::new("cp").with("open"))), Some(false));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The dialog manager's keys: Tab follows the controls in their order
    /// (one outside the tab stops skipped), Shift+Tab back, and Enter on a
    /// focused push button presses that button, not the dialog's Enter.
    #[test]
    fn tab_follows_the_stops_and_enter_presses_the_focused_button() {
        let ctx = egui::Context::default();
        let ids = std::cell::RefCell::new(Vec::new());
        let pressed = std::cell::RefCell::new(Vec::new());
        let mut t = 0.0;
        let mut pass = |events: Vec<egui::Event>| -> bool {
            t += 0.05;
            let mut raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0))), time: Some(t), events, ..Default::default() };
            take_dialog_tabs(&ctx, &mut raw);
            let mut enter = false;
            let _ = ctx.run(raw, |ctx| {
                dlg(ctx, "t").show(ctx, |ui| {
                    let (client, _) = ui.allocate_exact_size(Vec2::new(300.0, 100.0), egui::Sense::hover());
                    let r = |x: f32| Rect::from_min_size(client.min + Vec2::new(x, 10.0), Vec2::new(60.0, 23.0));
                    let a = win_button(ui, r(0.0), "A", true);
                    let mut c = String::new();
                    no_tab_stop(ui, |ui| win_edit(ui, r(70.0), egui::Id::new("c"), &mut c, false));
                    let b = win_button(ui, r(140.0), "B", false);
                    *ids.borrow_mut() = vec![a.id, b.id];
                    for (name, resp) in [("A", a), ("B", b)] {
                        if resp.clicked() {
                            pressed.borrow_mut().push(name);
                        }
                    }
                });
                enter = ctx.input(|i| i.key_pressed(egui::Key::Enter));
            });
            enter
        };
        let key = |key, shift| vec![egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: if shift { egui::Modifiers::SHIFT } else { egui::Modifiers::NONE } }];
        for _ in 0..3 {
            pass(vec![]);
        }
        let focused = || ctx.memory(|m| m.focused());
        pass(key(egui::Key::Tab, false));
        pass(vec![]);
        assert_eq!(focused(), Some(ids.borrow()[1]), "A (the first stop) → B, the edit skipped");
        pass(key(egui::Key::Tab, true));
        pass(vec![]);
        assert_eq!(focused(), Some(ids.borrow()[0]), "Shift+Tab back to A");
        pass(key(egui::Key::Tab, false));
        pass(vec![]);
        let dialog_saw_enter = pass(key(egui::Key::Enter, false));
        assert_eq!(*pressed.borrow(), vec!["B"]);
        assert!(!dialog_saw_enter, "the Enter went to B");
    }

    /// The Yes / No mnemonics are the first letters of the interface language's words (#348): in English «y» and «n»
    /// press them, not the Ukrainian «т» and «н».
    #[test]
    fn the_message_box_mnemonics_follow_the_language() {
        let _g = crate::i18n::isolate();
        assert!(crate::i18n::set_language("en"));
        let ctx = egui::Context::default();
        ctx.set_fonts(crate::app_fonts());
        let mut t = 0.0;
        let mut run = |events: Vec<Vec<egui::Event>>| {
            let mut got = None;
            for events in std::iter::repeat_n(vec![], 3).chain(events).chain(std::iter::repeat_n(vec![], 2)) {
                t += 0.05;
                let mut raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0))), time: Some(t), events, ..Default::default() };
                take_dialog_tabs(&ctx, &mut raw);
                let _ = ctx.run(raw, |ctx| {
                    dlg(ctx, "m").show(ctx, |ui| {
                        if let Some(k) = message_box(ui, MsgIcon::Question, "?", &[&tr("btn-yes"), &tr("btn-no"), &tr("btn-cancel")]) {
                            got = got.or(Some(k));
                        }
                    });
                });
            }
            got
        };
        assert_eq!(run(vec![vec![egui::Event::Text("n".into())]]), Some(1), "«&No»");
        assert_eq!(run(vec![vec![egui::Event::Text("y".into())]]), Some(0), "«&Yes»");
    }

    /// A dialog control's text longer than its slot shrinks to 85 % and then is cut with an ellipsis (design 6.2); one
    /// that fits is drawn as it is.
    #[test]
    fn a_dialog_text_longer_than_its_slot_shrinks_then_is_cut() {
        let ctx = egui::Context::default();
        ctx.set_fonts(crate::app_fonts());
        let _ = ctx.run(egui::RawInput::default(), |_| {});
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let font = dlg_font();
                let (same, f) = fit_dlg(ui, "OK", 100.0);
                assert_eq!((same.as_str(), f.size), ("OK", font.size));
                let long = "A text far longer than any dialog button can hold";
                let (cut, f) = fit_dlg(ui, long, 60.0);
                assert!(cut.ends_with('…') && cut.len() < long.len(), "{cut:?}");
                assert!((f.size - font.size * 0.85).abs() < 0.01, "{}", f.size);
                let natural = ui.fonts(|f| f.layout_no_wrap("Run the analysis".to_owned(), font.clone(), Color32::BLACK).size().x);
                let (mid, f) = fit_dlg(ui, "Run the analysis", natural * 0.92);
                assert!(!mid.ends_with('…') && f.size < font.size && f.size >= font.size * 0.85, "{mid:?} {}", f.size);
            });
        });
    }

    /// The English page-range message has a singular (M3 of the review): "1 page", not "1 pages".
    #[test]
    fn the_english_page_past_message_has_a_singular() {
        let _g = crate::i18n::isolate();
        assert!(crate::i18n::set_language("en"));
        let say = |n: i64| crate::i18n::tr_args("range-past", &[("n", n.into())]);
        assert!(say(1).ends_with("only 1 page."), "{}", say(1));
        assert!(say(5).ends_with("only 5 pages."), "{}", say(5));
    }

    /// The controls that take a text fit it themselves (M2 of the review): in a rectangle far too narrow each one
    /// draws its text shrunk and cut with an ellipsis, and in a wide one draws it whole. Removing the fit from any
    /// of them fails here.
    #[test]
    fn each_dialog_control_fits_its_text_to_its_rectangle() {
        fn texts(ctx: &egui::Context, draw: impl FnOnce(&mut egui::Ui)) -> Vec<String> {
            let mut draw = Some(draw);
            let out = ctx.run(egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(900.0, 400.0))), ..Default::default() }, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    if let Some(d) = draw.take() {
                        d(ui)
                    }
                });
            });
            out.shapes
                .iter()
                .filter_map(|c| match &c.shape {
                    egui::epaint::Shape::Text(t) => Some(t.galley.text().to_owned()),
                    _ => None,
                })
                .collect()
        }
        let ctx = egui::Context::default();
        ctx.set_fonts(crate::app_fonts());
        let _ = ctx.run(egui::RawInput::default(), |_| {});
        let long = "A text far longer than any control of a dialog can hold";
        let narrow = Rect::from_min_size(Pos2::new(20.0, 20.0), Vec2::new(90.0, 20.0));
        let wide = Rect::from_min_size(Pos2::new(20.0, 20.0), Vec2::new(600.0, 20.0));
        type Draw = fn(&mut egui::Ui, Rect, &str);
        let controls: [(&str, Draw); 5] = [
            ("button", |ui, r, t| {
                win_button(ui, r, t, false);
            }),
            ("group", |ui, r, t| win_group(ui, r, t)),
            ("radio", |ui, r, t| {
                win_radio_en(ui, r, t, false, true);
            }),
            ("check", |ui, r, t| {
                win_check_ex(ui, r, t, false, true, false);
            }),
            ("label", |ui, r, t| win_label_fit(ui, r, t, false, true)),
        ];
        for (name, draw) in controls {
            let cut = texts(&ctx, |ui| draw(ui, narrow, long));
            assert!(cut.iter().any(|t| t.ends_with('…') && t.len() < long.len()), "{name}: {cut:?}");
            let whole = texts(&ctx, |ui| draw(ui, wide, long));
            assert!(whole.iter().any(|t| t == long), "{name}: {whole:?}");
        }
    }

    /// A radio button's text, however tightly it fits, ends inside its rectangle at every scaling step: the room is
    /// taken from the same offset the text starts at (the disc and its gap, scaled like the disc).
    #[test]
    fn a_radio_text_never_ends_past_its_rectangle() {
        let _g = crate::i18n::isolate();
        let ctx = egui::Context::default();
        ctx.set_fonts(crate::app_fonts());
        let _ = ctx.run(egui::RawInput::default(), |_| {});
        let text = "A radio text of middling length";
        for dpi in [96, 120, 144, 158, 192] {
            crate::dpi::set(dpi);
            let mut w = crate::dpi::s(16.0) + 60.0;
            while w < crate::dpi::s(16.0) + 400.0 {
                w += 0.5;
                let r = Rect::from_min_size(Pos2::new(20.0, 20.0), Vec2::new(w, 20.0));
                let out = ctx.run(egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(900.0, 400.0))), ..Default::default() }, |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        win_radio_en(ui, r, text, false, true);
                    });
                });
                for c in &out.shapes {
                    if let egui::epaint::Shape::Text(t) = &c.shape {
                        let end = t.pos.x + t.galley.size().x;
                        assert!(end <= r.right() + 0.01, "at {dpi} dpi, width {w}: the text ends at {end}, past {}", r.right());
                    }
                }
            }
        }
        crate::dpi::set(96);
    }

    /// A message box as user32 runs it: ← from the first button goes round
    /// to the last, Enter presses the focused one, and «Ні»'s letter
    /// presses «Ні» (as Yes / No / Cancel boxes do; «n» answers No).
    #[test]
    fn a_message_box_takes_arrows_and_its_mnemonics() {
        let run = |keys: Vec<Vec<egui::Event>>| -> Option<usize> {
            let ctx = egui::Context::default();
            let mut t = 0.0;
            let mut got = None;
            for events in std::iter::repeat_n(vec![], 3).chain(keys).chain(std::iter::repeat_n(vec![], 2)) {
                t += 0.05;
                let mut raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0))), time: Some(t), events, ..Default::default() };
                take_dialog_tabs(&ctx, &mut raw);
                let _ = ctx.run(raw, |ctx| {
                    dlg(ctx, "m").show(ctx, |ui| {
                        if let Some(k) = message_box(ui, MsgIcon::Question, "?", &[&tr("btn-yes"), &tr("btn-no"), &tr("btn-cancel")]) {
                            got = got.or(Some(k));
                        }
                    });
                });
            }
            got
        };
        let key = |key| vec![egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE }];
        assert_eq!(run(vec![vec![egui::Event::Text("н".into())]]), Some(1), "«&Ні»");
        assert_eq!(run(vec![key(egui::Key::ArrowLeft), vec![], key(egui::Key::Enter)]), Some(2), "round to «Cancel»");
        assert_eq!(run(vec![key(egui::Key::ArrowRight), vec![], key(egui::Key::Enter)]), Some(1));
    }

    /// A message box over a dialog takes the focus to its button, and on
    /// closing the dialog's own focus comes back (Win32 restores it).
    #[test]
    fn a_message_box_gives_the_dialogs_focus_back() {
        let ctx = egui::Context::default();
        let box_up = std::cell::Cell::new(false);
        let ids = std::cell::RefCell::new(Vec::new());
        let mut t = 0.0;
        let mut pass = |events: Vec<egui::Event>| {
            t += 0.05;
            let mut raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0))), time: Some(t), events, ..Default::default() };
            take_dialog_tabs(&ctx, &mut raw);
            let _ = ctx.run(raw, |ctx| {
                dlg(ctx, "p").show(ctx, |ui| {
                    let (client, _) = ui.allocate_exact_size(Vec2::new(300.0, 100.0), egui::Sense::hover());
                    let r = |x: f32| Rect::from_min_size(client.min + Vec2::new(x, 10.0), Vec2::new(60.0, 23.0));
                    let a = win_button(ui, r(0.0), "A", true);
                    let b = win_button(ui, r(70.0), "B", false);
                    *ids.borrow_mut() = vec![a.id, b.id];
                });
                if box_up.get() {
                    dlg(ctx, "m").show(ctx, |ui| {
                        if message_box(ui, MsgIcon::Exclamation, "!", &["OK"]).is_some() {
                            box_up.set(false);
                        }
                    });
                }
            });
        };
        let key = |key| vec![egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE }];
        for _ in 0..3 {
            pass(vec![]);
        }
        pass(key(egui::Key::Tab));
        pass(vec![]);
        let b = ids.borrow()[1];
        assert_eq!(ctx.memory(|m| m.focused()), Some(b));
        box_up.set(true);
        for _ in 0..3 {
            pass(vec![]);
        }
        assert_ne!(ctx.memory(|m| m.focused()), Some(b), "the box's OK has it");
        pass(key(egui::Key::Enter));
        for _ in 0..3 {
            pass(vec![]);
        }
        assert!(!box_up.get(), "Enter pressed OK");
        assert_eq!(ctx.memory(|m| m.focused()), Some(b), "back on B");
    }

    /// The arrows' groups: a run of one kind from its start, round at its
    /// end; another kind or a group box starts the next.
    #[test]
    fn an_arrow_steps_round_its_group() {
        let id = |n: u32| egui::Id::new(("g", n));
        let items = [(id(0), GroupKind::Other, true, true), (id(1), GroupKind::Radio, true, true), (id(2), GroupKind::Radio, false, true), (id(3), GroupKind::Radio, false, true), (id(4), GroupKind::Push, true, true), (id(5), GroupKind::Push, false, true)];
        assert_eq!(group_step(&items, 1, false), 2);
        assert_eq!(group_step(&items, 3, false), 1, "round to the first radio");
        assert_eq!(group_step(&items, 1, true), 3, "back round to the last");
        assert_eq!(group_step(&items, 5, false), 4);
    }

    /// A span that mixes kinds (the zero page: the radios after the combo
    /// box of «Ic» have no WS_GROUP): ↑ from the first radio focuses that
    /// combo box (it is not clicked), ↓ from the last goes round to it, and
    /// the combo box keeps its arrows. The template's order is not the
    /// drawing order here (the radios are drawn first).
    #[test]
    fn an_arrow_reaches_the_combo_of_a_mixed_span() {
        let ctx = egui::Context::default();
        let ids = std::cell::RefCell::new(Vec::new());
        let choice = std::cell::Cell::new(0usize);
        let mut t = 0.0;
        let mut pass = |events: Vec<egui::Event>| {
            t += 0.05;
            let mut raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0))), time: Some(t), events, ..Default::default() };
            take_dialog_tabs(&ctx, &mut raw);
            let _ = ctx.run(raw, |ctx| {
                dlg(ctx, "t").show(ctx, |ui| {
                    let (client, _) = ui.allocate_exact_size(Vec2::new(300.0, 200.0), egui::Sense::hover());
                    let r = |y: f32| Rect::from_min_size(client.min + Vec2::new(10.0, y), Vec2::new(150.0, 18.0));
                    group_continue(ui);
                    tab_index(ui, 3);
                    let a = win_radio_en(ui, r(40.0), "a", true, true);
                    tab_index(ui, 3);
                    let b = win_radio_en(ui, r(70.0), "b", false, true);
                    let items = vec!["x".to_string(), "y".to_string(), "z".to_string()];
                    tab_index(ui, 2);
                    if let Some(k) = win_combo_list(ui, r(10.0), egui::Id::new("combo"), &items, choice.get(), true) {
                        choice.set(k);
                    }
                    let _ = (a, b);
                    *ids.borrow_mut() = vec![egui::Id::new("combo")];
                });
            });
        };
        let key = |key| vec![egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE }];
        for _ in 0..3 {
            pass(vec![]);
        }
        let combo = ids.borrow()[0];
        let focused = || ctx.memory(|m| m.focused());
        // Tab: combo (2), radio a (3, the checked one); ↑ from it.
        pass(key(egui::Key::Tab));
        pass(vec![]);
        assert!(focused().is_some_and(|f| f != combo), "the checked radio holds the focus");
        pass(key(egui::Key::ArrowUp));
        pass(vec![]);
        assert_eq!(focused(), Some(combo), "↑ from the first radio reaches the combo box");
        assert_eq!(choice.get(), 0, "it is focused, not stepped");
        pass(key(egui::Key::ArrowDown));
        pass(vec![]);
        assert_eq!((focused(), choice.get()), (Some(combo), 1), "the combo box keeps its arrows");
    }

    /// A disabled control stays in its span and the arrows step over it (the
    /// dialog manager's way); with nothing else enabled in the span they stay.
    #[test]
    fn a_disabled_control_is_skipped_by_the_arrows() {
        let id = |n: u32| egui::Id::new(("g", n));
        let items = [(id(0), GroupKind::Push, true, true), (id(1), GroupKind::Push, false, false), (id(2), GroupKind::Push, false, true), (id(3), GroupKind::Push, true, false), (id(4), GroupKind::Push, false, true)];
        assert_eq!(group_step(&items, 0, false), 2, "↓ past the disabled one");
        assert_eq!(group_step(&items, 2, true), 0, "↑ past it");
        assert_eq!(group_step(&items, 2, false), 0, "round to the first");
        assert_eq!(group_step(&items, 4, false), 4, "alone in its span: stays");
        assert_eq!(group_step(&items, 4, true), 4);
    }

    /// ↓ on a focused radio focuses and clicks the next one of its frame
    /// (e.g. the frequency settings' «Абсолютні величини» → «У відсотках (нормалізовано)»), not the
    /// next frame's.
    #[test]
    fn an_arrow_checks_the_next_radio_of_its_frame() {
        let ctx = egui::Context::default();
        let checked = std::cell::Cell::new([0usize, 0]);
        let at = std::cell::RefCell::new(Vec::new());
        let mut t = 0.0;
        let mut pass = |events: Vec<egui::Event>| {
            t += 0.05;
            let mut raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0))), time: Some(t), events, ..Default::default() };
            take_dialog_tabs(&ctx, &mut raw);
            let _ = ctx.run(raw, |ctx| {
                dlg(ctx, "t").show(ctx, |ui| {
                    let (client, _) = ui.allocate_exact_size(Vec2::new(300.0, 200.0), egui::Sense::hover());
                    let r = |y: f32| Rect::from_min_size(client.min + Vec2::new(10.0, y), Vec2::new(150.0, 18.0));
                    *at.borrow_mut() = vec![r(20.0)];
                    for (g, top) in [(0usize, 0.0f32), (1, 100.0)] {
                        win_group(ui, Rect::from_min_size(client.min + Vec2::new(0.0, top), Vec2::new(200.0, 90.0)), "G");
                        for k in 0..2 {
                            if win_radio_en(ui, r(top + 20.0 + 25.0 * k as f32), &format!("{g}{k}"), checked.get()[g] == k, true) {
                                let mut c = checked.get();
                                c[g] = k;
                                checked.set(c);
                            }
                        }
                    }
                });
            });
        };
        for _ in 0..3 {
            pass(vec![]);
        }
        let a = at.borrow()[0].center();
        let button = |pressed| egui::Event::PointerButton { pos: a, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
        pass(vec![egui::Event::PointerMoved(a), button(true)]);
        pass(vec![button(false)]);
        pass(vec![]);
        let key = |key| vec![egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE }];
        pass(key(egui::Key::ArrowDown));
        pass(vec![]);
        assert_eq!(checked.get(), [1, 0], "the frame's second, the other frame untouched");
        pass(key(egui::Key::ArrowDown));
        pass(vec![]);
        assert_eq!(checked.get(), [0, 0], "round to the first");
    }

    /// #460: in a dialog whose client scrolls (a frame of ten radios 60 px apart, 700 px tall, on a 300 px screen), ↓
    /// and ↑ along the frame give the next radio the focus, which it keeps, and bring it wholly into the view.
    #[test]
    fn an_arrow_brings_the_radio_it_focuses_into_a_scrolled_dialogs_view() {
        let ctx = egui::Context::default();
        let checked = std::cell::Cell::new(0usize);
        // Each pass: the radios' ids and places, and the view (the scroll area's clip less its margin).
        let seen = std::cell::RefCell::new((Vec::<(egui::Id, Rect)>::new(), Rect::NOTHING));
        let mut t = 0.0;
        let mut pass = |events: Vec<egui::Event>| {
            t += 0.05;
            let mut raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 300.0))), time: Some(t), events, ..Default::default() };
            take_dialog_tabs(&ctx, &mut raw);
            let _ = ctx.run(raw, |ctx| {
                dlg(ctx, "t").show(ctx, |ui| {
                    let (client, _) = ui.allocate_exact_size(Vec2::new(300.0, 700.0), egui::Sense::hover());
                    win_group(ui, Rect::from_min_size(client.min, Vec2::new(200.0, 660.0)), "G");
                    let mut radios = Vec::new();
                    for k in 0..10 {
                        let r = Rect::from_min_size(client.min + Vec2::new(10.0, 30.0 + 60.0 * k as f32), Vec2::new(150.0, 18.0));
                        radios.push((radio_id(ui, r, &format!("{k}")), r));
                        if win_radio_en(ui, r, &format!("{k}"), checked.get() == k, true) {
                            checked.set(k);
                        }
                    }
                    *seen.borrow_mut() = (radios, ui.clip_rect().shrink(ui.visuals().clip_rect_margin));
                });
            });
        };
        for _ in 0..4 {
            pass(vec![]);
        }
        let first = seen.borrow().0[0].1.center();
        let button = |pressed| egui::Event::PointerButton { pos: first, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
        pass(vec![egui::Event::PointerMoved(first), button(true)]);
        pass(vec![button(false), egui::Event::PointerGone]);
        pass(vec![]);
        let (radios, view) = seen.borrow().clone();
        assert_eq!(ctx.memory(|m| m.focused()), Some(radios[0].0), "the press focused the first radio");
        assert!(radios.iter().any(|r| !view.contains_rect(r.1)), "the frame reaches past the view: {view:?}");
        let key = |key| vec![egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE }];
        let steps: Vec<(egui::Key, usize)> = (1..10).map(|k| (egui::Key::ArrowDown, k)).chain((0..9).rev().map(|k| (egui::Key::ArrowUp, k))).collect();
        for (arrow, k) in steps {
            pass(key(arrow));
            for p in 0..2 {
                pass(vec![]);
                let (radios, view) = seen.borrow().clone();
                assert_eq!(ctx.memory(|m| m.focused()), Some(radios[k].0), "{arrow:?} to radio {k}, pass {p}: it has the focus");
                if p == 1 {
                    assert!(view.expand(0.5).contains_rect(radios[k].1), "{arrow:?} to radio {k}: {:?} lies outside the view {view:?}", radios[k].1);
                }
            }
            assert_eq!(checked.get(), k, "the arrow checked radio {k}");
        }
    }

    /// A press on an unchecked radio gives it the focus, which it keeps as
    /// it gets checked (the frequency settings' «Абсолютні величини» shows the
    /// focus rect and the edit loses its selection).
    #[test]
    fn a_press_on_an_unchecked_radio_focuses_it() {
        let ctx = egui::Context::default();
        let checked = std::cell::Cell::new(0);
        let at = std::cell::RefCell::new(Vec::new());
        let mut t = 0.0;
        let mut pass = |events: Vec<egui::Event>| {
            t += 0.05;
            let mut raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0))), time: Some(t), events, ..Default::default() };
            take_dialog_tabs(&ctx, &mut raw);
            let _ = ctx.run(raw, |ctx| {
                dlg(ctx, "t").show(ctx, |ui| {
                    let (client, _) = ui.allocate_exact_size(Vec2::new(300.0, 100.0), egui::Sense::hover());
                    let mut e = String::from("1");
                    let first = ui.memory(|m| m.focused().is_none());
                    win_edit(ui, Rect::from_min_size(client.min + Vec2::new(10.0, 5.0), Vec2::new(60.0, 20.0)), egui::Id::new("e"), &mut e, first);
                    let r = |y: f32| Rect::from_min_size(client.min + Vec2::new(10.0, y), Vec2::new(150.0, 18.0));
                    *at.borrow_mut() = vec![r(40.0), r(65.0)];
                    for k in 0..2 {
                        if win_radio_en(ui, r(40.0 + 25.0 * k as f32), if k == 0 { "A" } else { "B" }, checked.get() == k, true) {
                            checked.set(k);
                        }
                    }
                });
            });
        };
        for _ in 0..3 {
            pass(vec![]);
        }
        let edit = ctx.memory(|m| m.focused());
        assert!(edit.is_some(), "the edit starts focused");
        let b = at.borrow()[1].center();
        let button = |pressed| egui::Event::PointerButton { pos: b, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
        pass(vec![egui::Event::PointerMoved(b), button(true)]);
        pass(vec![]);
        let held = ctx.memory(|m| m.focused());
        pass(vec![button(false)]);
        pass(vec![]);
        assert_eq!(checked.get(), 1, "B checked on the release");
        assert!(held.is_some() && ctx.memory(|m| m.focused()) == held, "B focused from the press on");
        assert_ne!(held, edit);
    }

    /// #78: the client's margin is 7 dialog units each way in its own unit
    /// (x by the width unit, y by the height unit): 11 × 11 px at 100 %,
    /// 12 × 14 at 125 %, 16 × 17 at 150 %.
    /// The (fill, stroke colour) of the plain rectangles among `shapes`, nested shapes flattened.
    fn rects(shapes: &[egui::epaint::ClippedShape]) -> Vec<(Color32, Color32)> {
        fn walk(s: &egui::Shape, out: &mut Vec<(Color32, Color32)>) {
            match s {
                egui::Shape::Rect(r) => out.push((r.fill, if r.stroke.width > 0.0 { r.stroke.color } else { Color32::TRANSPARENT })),
                egui::Shape::Vec(v) => v.iter().for_each(|s| walk(s, out)),
                _ => {}
            }
        }
        let mut out = Vec::new();
        shapes.iter().for_each(|c| walk(&c.shape, &mut out));
        out
    }

    fn run_frame(ctx: &egui::Context, events: Vec<egui::Event>, add: impl FnMut(&egui::Context)) -> Vec<(Color32, Color32)> {
        let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(400.0, 300.0))), events, ..Default::default() };
        rects(&ctx.run(raw, add).shapes)
    }

    /// The flat look: a push button has the pale `border` outline at rest and an `accent` one when it is the
    /// default; a hovered one is filled `sunken`.
    #[test]
    fn a_push_button_has_the_pale_outline_and_the_default_one_the_accent() {
        let r = Rect::from_min_size(Pos2::new(20.0, 20.0), Vec2::new(75.0, 23.0));
        let ctx = egui::Context::default();
        let rest = run_frame(&ctx, vec![], |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                win_button(ui, r, "OK", false);
                win_button(ui, r.translate(Vec2::new(100.0, 0.0)), "OK2", true);
            });
        });
        let strokes = |v: &[(Color32, Color32)], c: Color32| v.iter().filter(|(_, s)| *s == c).count();
        assert_eq!(strokes(&rest, crate::theme::BORDER), 1, "{rest:?}");
        assert_eq!(strokes(&rest, crate::theme::ACCENT), 1, "{rest:?}");
        // The pointer on it: the `sunken` fill.
        let ctx = egui::Context::default();
        let mut hovered = Vec::new();
        for _ in 0..3 {
            hovered = run_frame(&ctx, vec![egui::Event::PointerMoved(r.center())], |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    win_button(ui, r, "OK", false);
                });
            });
        }
        assert!(hovered.iter().any(|(f, s)| *f == crate::theme::SUNKEN && *s == Color32::TRANSPARENT), "{hovered:?}");
    }

    /// An edit field is white with the `border` outline, `accent` with the focus.
    #[test]
    fn an_edit_field_is_outlined_and_its_focus_ring_is_the_accent() {
        let r = Rect::from_min_size(Pos2::new(20.0, 20.0), Vec2::new(120.0, 20.0));
        let ctx = egui::Context::default();
        let mut text = String::from("12");
        let id = egui::Id::new("ed");
        let mut frame = |focus: bool| {
            let t = &mut text;
            run_frame(&ctx, vec![], |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    win_edit(ui, r, id, t, focus);
                });
            })
        };
        let plain = frame(false);
        assert!(plain.iter().any(|(_, s)| *s == crate::theme::BORDER) && !plain.iter().any(|(_, s)| *s == crate::theme::ACCENT), "{plain:?}");
        let _ = frame(true);
        let focused = frame(false);
        assert!(focused.iter().any(|(_, s)| *s == crate::theme::ACCENT), "{focused:?}");
    }

    #[test]
    fn the_default_margin_is_seven_units_each_way() {
        for (dpi, want) in [(96, (11.0, 11.0)), (120, (12.0, 14.0)), (144, (16.0, 17.0))] {
            crate::dpi::set(dpi);
            assert_eq!((default_margin().x, default_margin().y), want, "{dpi}");
        }
        crate::dpi::set(96);
    }

    /// #78 at 150 %: `dp` maps a control's position and size each as the
    /// dialog manager does (MulDiv of x, y, cx, cy on their own, not of the
    /// far edge): «Коефіцієнти трансформації»' OK (181, 234, 73 × 14 DLU)
    /// and list (7, 7, 327 × 221), «Параметри сторінки»' buttons.
    #[test]
    fn dp_maps_sizes_as_lengths() {
        crate::dpi::set(144);
        let client = Rect::from_min_size(Pos2::ZERO, Vec2::new(900.0, 700.0));
        let r = dp(client, 272.0, 380.0, 110.0, 23.0);
        assert_eq!((r.min.x, r.min.y, r.width(), r.height()), (407.0, 556.0, 164.0, 33.0));
        let r = dp(client, 11.0, 11.0, 491.0, 359.0);
        assert_eq!((r.min.x, r.min.y, r.width(), r.height()), (16.0, 17.0, 736.0, 525.0));
        crate::dpi::set(96);
    }

    /// #78 through `dlg()`: a dialog that keeps the default margin has the
    /// 7 dialog units each way in the client's own units around its
    /// content (120 dpi: 12 across, 14 down) inside the 1 px frame and the
    /// 31 px caption.
    #[test]
    fn a_default_margin_dialog_insets_its_client_by_seven_units() {
        crate::dpi::set(120);
        let ctx = egui::Context::default();
        let mut area = None;
        for pass in 0..3 {
            let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1000.0, 800.0))), time: Some(pass as f64 * 0.1), ..Default::default() };
            let _ = ctx.run(raw, |ctx| {
                dlg(ctx, "Поле").collapsible(false).resizable(false).show(ctx, |ui| {
                    ui.allocate_exact_size(Vec2::new(200.0, 60.0), egui::Sense::hover());
                });
            });
            area = ctx.memory(|m| m.area_rect(egui::Id::new("Поле")));
        }
        let a = area.expect("the dialog is up");
        assert_eq!((a.width(), a.height()), (200.0 + 24.0 + 2.0, 31.0 + 60.0 + 28.0 + 2.0));
        crate::dpi::set(96);
    }
}
