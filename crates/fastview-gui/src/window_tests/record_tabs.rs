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
    let raw = next_input(&ctx, Vec2::new(1320.0, 860.0), vec![]);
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

/// A window over `names.len()` demo records of these names, the program's fonts loaded, the `active` one in front.
fn named(names: &[&str], active: usize) -> Win {
    let mut app = demo(&vec![app::Command::Demo; names.len() - 1]);
    for (d, n) in app.docs.iter_mut().zip(names) {
        d.path = Some(std::path::PathBuf::from(n));
    }
    app.dispatch(app::Command::ActivateDoc(active));
    // The oscillogram alone: the whole width is the strip's.
    for p in [app::Pane::Circle, app::Pane::Differential, app::Pane::Vector, app::Pane::Frequency] {
        if app.pane_checked(p) {
            app.dispatch(app::Command::TogglePane(p));
        }
    }
    let mut w = Win::over(app);
    w.ctx.set_fonts(app_fonts());
    w.idle(3);
    w
}

/// The names of the drawing (#647).
const NAMES: [&str; 4] = ["demo_fault.cfg", "ПС-1 02.03.cfg", "ДЗ Л-3 пуск.cff", "Т-1 диф.cfg"];

/// The frame's shapes inside `r`, the groups flattened.
fn shapes_in(w: &mut Win, r: Rect) -> Vec<egui::Shape> {
    fn flat(s: egui::Shape, out: &mut Vec<egui::Shape>) {
        match s {
            egui::Shape::Vec(v) => v.into_iter().for_each(|s| flat(s, out)),
            s => out.push(s),
        }
    }
    let mut out = Vec::new();
    w.shapes().into_iter().for_each(|c| flat(c.shape, &mut out));
    out.retain(|s| r.expand(0.6).contains_rect(s.visual_bounding_rect()));
    out
}

/// The name drawn on the tab `r`: its text's shape.
fn drawn_name(w: &mut Win, r: Rect) -> egui::epaint::TextShape {
    shapes_in(w, r).into_iter().find_map(|s| if let egui::Shape::Text(t) = s { Some(t) } else { None }).expect("a name on the tab")
}

/// The record tabs as drawn (#647), at 100, 125, 150 and 200 %: a strip 28 high right under the ribbon's line, each tab as
/// high as the strip and 50 wider than its name (14 before it, 36 after it), the tabs side by side from the left edge of the view.
#[test]
fn record_tabs_are_28_high_and_as_wide_as_their_names() {
    for (d, high, pad, before) in [(96, 28.0, 50.0, 14.0), (120, 35.0, 63.0, 18.0), (144, 42.0, 75.0, 21.0), (192, 56.0, 100.0, 28.0)] {
        dpi::with_dpi(d, || {
            let mut w = named(&NAMES, 0);
            let strip = w.app.geo.mdi_strips[0];
            let ribbon = egui::containers::panel::PanelState::load(&w.ctx, egui::Id::new("top")).expect("the ribbon").rect;
            assert_eq!((strip.top(), strip.height()), (ribbon.bottom(), high), "{d} dpi: no empty strip above");
            let mut at = strip.left() + 1.0;
            for (k, r) in w.app.geo.doc_tab_rects.clone().into_iter().enumerate() {
                assert_eq!((r.left(), r.y_range()), (at, strip.y_range()), "{d} dpi, tab {k}");
                let t = drawn_name(&mut w, r);
                assert_eq!((t.galley.text(), t.pos.x - r.left()), (NAMES[k], before), "{d} dpi, tab {k}");
                let more = r.width() - t.galley.size().x;
                assert!((pad..pad + 1.0).contains(&more), "{d} dpi, tab {k}: {more} wider than its name");
                at = r.right();
            }
        });
    }
}

/// The names of all tabs, those with numbers and those without, the front one in its semibold, the ones shrunk or cut where more
/// are open than fit, stand on one line to the pixel, about 18.5 down as drawn: a name does not move up or down when its tab
/// comes to the front or the row fills.
#[test]
fn all_names_stand_on_one_line() {
    let few = ["rec_07.cfg", "front.cfg", "demo_fault.cfg", "Т-1 диф.cfg", "запис.cff"];
    // Names of every length from whole to cut: in a full row each is shrunk by another part.
    let many: Vec<String> = (0..14).map(|k| format!("{}{}.cfg", "запис".chars().cycle().take(k % 7).collect::<String>(), if k % 2 == 0 { k.to_string() } else { "Л".into() })).collect();
    let many: Vec<&str> = many.iter().map(String::as_str).collect();
    for d in [96, 120, 144, 168, 192] {
        dpi::with_dpi(d, || {
            let mut line = None;
            let mut sizes = std::collections::BTreeSet::new();
            for (names, fronts) in [(&few[..], 0..few.len()), (&many[..], 0..many.len())] {
                for front in fronts {
                    let mut w = named(names, front);
                    let tabs: Vec<Rect> = w.app.geo.doc_tab_rects.iter().copied().filter(|r| r.width() > 0.0).collect();
                    for r in tabs {
                        let t = drawn_name(&mut w, r);
                        sizes.insert(t.galley.job.sections[0].format.font_id.size.to_bits());
                        let foot = t.pos.y + crate::widgets::text::baseline(&w.ctx, &t.galley) - r.top();
                        let line = *line.get_or_insert(foot);
                        assert!((line - 18.5 * dpi::k()).abs() < 1.5, "{d} dpi: {line}");
                        assert_eq!(foot, line, "{d} dpi, {} names, {front} in front: {}", names.len(), t.galley.text());
                    }
                }
            }
            assert!(sizes.len() > 2, "{d} dpi: shrunk names among them");
        });
    }
}

/// The active tab is a `checked` box in an `accent` outline over the whole tab, square, its name in semibold; the others
/// have no box. Dividers, 16 high, stand after every other tab, none beside the active one.
#[test]
fn the_active_tab_is_framed_and_dividers_stand_between_the_others() {
    let pal = theme::palette();
    let bold = egui::FontFamily::Name("bold".into());
    for active in 0..4 {
        let mut w = named(&NAMES, active);
        let (strip, tabs) = (w.app.geo.mdi_strips[0], w.app.geo.doc_tab_rects.clone());
        let boxes: Vec<(Rect, egui::Color32, egui::Color32, egui::Rounding)> = w.shapes().iter().filter_map(|c| outline::read(&c.shape).map(|(r, f, l)| (r, f, l, if let egui::Shape::Vec(v) = &c.shape { if let egui::Shape::Rect(r) = &v[0] { r.rounding } else { egui::Rounding::ZERO } } else { egui::Rounding::ZERO }))).filter(|b| tabs.iter().any(|t| t.center().distance(b.0.center()) < 2.0 && b.0.width() > 20.0)).collect();
        assert_eq!(boxes, [(tabs[active], pal.checked, pal.accent, egui::Rounding::ZERO)], "{active} active");
        for (k, r) in tabs.iter().enumerate() {
            let t = drawn_name(&mut w, *r);
            let strong = t.galley.job.sections.iter().any(|s| s.format.font_id.family == bold);
            assert_eq!(strong, k == active, "{active} active: the name of {k}");
        }
        let lines: Vec<(f32, f32, f32)> = shapes_in(&mut w, strip).iter().filter_map(|s| if let egui::Shape::LineSegment { points: [a, b], .. } = s { (a.x == b.x).then_some((a.x.floor(), a.y - strip.top(), b.y - strip.top())) } else { None }).collect();
        let want: Vec<(f32, f32, f32)> = (0..4).filter(|&k| k != active && k + 1 != active).map(|k| (tabs[k].right(), 6.0, 22.0)).collect();
        assert_eq!(lines, want, "{active} active");
    }
}

/// Every tab has its ✕, its middle 18.5 from the tab's right end: a press there closes that record, and another one that is
/// active stays so.
#[test]
fn every_tab_has_a_cross_that_closes_its_record() {
    for closed in 0..4 {
        let mut w = named(&NAMES, 1);
        let r = w.app.geo.doc_tab_rects[closed];
        let at = Pos2::new(r.right() - 18.5, r.center().y);
        w.press(egui::PointerButton::Primary, at, at);
        let left: Vec<String> = w.app.docs.iter().map(|d| d.title()).collect();
        let want: Vec<&str> = NAMES.iter().enumerate().filter(|(k, _)| *k != closed).map(|(_, n)| *n).collect();
        assert_eq!(left, want);
        let active = w.app.active_doc().unwrap().title();
        assert_eq!(active, if closed == 1 { NAMES[2] } else { NAMES[1] }, "{closed} closed");
    }
}

/// The diagram tabs' layout (the controller's ruling): 162 while they fit, evenly shrunk down to 80, then as many as fit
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
                assert!(r.width() >= 80.0 * k - 1.0 && r.width() <= 240.0 * k + 1.0, "{dpi_step} dpi {n}: {}", r.width());
            }
            if n <= 2 && dpi_step <= 158 {
                assert_eq!(shown.len(), n, "{dpi_step} dpi: {n} fit; btn {btn:?} rects {:?}", app.geo.doc_tab_rects);
            }
        }
    }
    }
    dpi::set(96);
}

/// The accent dots drawn inside `r`: their middles and radii.
fn dots(w: &mut Win, r: Rect) -> Vec<(Pos2, f32)> {
    shapes_in(w, r).iter().filter_map(|s| if let egui::Shape::Circle(c) = s { (c.fill == theme::ACCENT).then_some((c.center, c.radius)) } else { None }).collect()
}

/// The texts on the screen with the pointer resting at `at`.
fn texts_over(w: &mut Win, at: Pos2) -> Vec<String> {
    w.run(vec![egui::Event::PointerMoved(at)]);
    w.idle(14);
    w.shapes().iter().filter_map(|c| if let egui::Shape::Text(t) = &c.shape { Some(t.galley.text().to_string()) } else { None }).collect()
}

/// A record with unsaved changes, active or not, in its group or another one, has a dot before its name, 9 in and 6 wide (#647):
/// its name moves by 3 for it and its tab stays as wide. A record that closes without a question has none.
#[test]
fn a_dot_marks_a_record_with_unsaved_changes() {
    for split in [false, true] {
        for active in [0, 1] {
            let mut w = named(&NAMES, active);
            if split {
                w.app.new_group_after(1, 0, true);
                w.app.dispatch(app::Command::ActivateDoc(active));
                w.idle(3);
            }
            let tab = |w: &Win| w.app.geo.doc_tab_rects[0];
            let r = tab(&w);
            let x = drawn_name(&mut w, r).pos.x;
            assert_eq!((dots(&mut w, r), x - r.left()), (vec![], 14.0), "split {split}, {active} active: saved");
            w.app.docs[0].set.modified = true;
            w.idle(1);
            assert_eq!(tab(&w), r, "as wide as before");
            assert_eq!(dots(&mut w, r), [(r.left_top() + Vec2::new(9.0, 14.0), 3.0)], "split {split}, {active} active: unsaved");
            assert_eq!(drawn_name(&mut w, r).pos.x - r.left(), 17.0);
            let others = w.app.geo.doc_tab_rects[1..].to_vec();
            assert!(others.into_iter().all(|o| dots(&mut w, o).is_empty()), "the others have none");
            w.app.docs[0].path = Some(std::path::PathBuf::from("demo.STO"));
            w.idle(1);
            let r = tab(&w);
            assert_eq!(dots(&mut w, r), [], "it closes without a question");
        }
    }
}

/// The dot has its tooltip: the name with a dot before it and what the dot means, in both languages; a saved record with its
/// whole name on the tab has none.
#[test]
fn the_dot_is_explained_in_the_tooltip() {
    let _l = i18n::isolate();
    for (lang, says) in [("uk", "Є незбережені зміни."), ("en", "There are unsaved changes.")] {
        i18n::set_language(lang);
        let mut w = named(&NAMES, 1);
        let tab = w.app.geo.doc_tab_rects[0];
        let at = drawn_name(&mut w, tab).pos + Vec2::new(5.0, 5.0);
        assert!(!texts_over(&mut w, at).iter().any(|t| t.contains('●') || t == says), "{lang}: saved");
        w.app.docs[0].set.modified = true;
        w.run(vec![egui::Event::PointerMoved(Pos2::new(5.0, 5.0))]);
        let texts = texts_over(&mut w, at);
        assert!(texts.iter().any(|t| t == "● demo_fault.cfg") && texts.iter().any(|t| t == says), "{lang}: {texts:?}");
    }
}

/// The ▾ list has the dot before the names of the same records.
#[test]
fn the_list_of_records_has_the_dots() {
    let mut w = named(&["a.cfg", "b.cfg", "c.cfg"], 0);
    w.app.docs[1].set.modified = true;
    let btn = w.app.geo.list_buttons[0].center();
    w.press(egui::PointerButton::Primary, btn, btn);
    assert!(w.app.mdi.doc_list_open);
    let strip = w.app.geo.mdi_strips[0];
    let under = Rect::from_min_max(Pos2::new(0.0, strip.bottom()), Pos2::new(1320.0, 860.0));
    let rows: Vec<Rect> = ["a.cfg", "b.cfg"].iter().map(|n| shapes_in(&mut w, under).iter().find_map(|s| if let egui::Shape::Text(t) = s { (t.galley.text() == *n).then(|| t.visual_bounding_rect()) } else { None }).expect("its row")).collect();
    let found = dots(&mut w, under);
    assert_eq!(found.len(), 1, "{found:?}");
    let (at, r) = found[0];
    assert!((at.y - rows[1].center().y).abs() < 2.0 && at.x + r < rows[1].left() && at.x > rows[1].left() - 12.0, "{at:?} before {:?}", rows[1]);
    assert_eq!(rows[0].left(), rows[1].left(), "the names stay in line");
}

/// What a change marks as the frame ends is on the tab without waiting for an input, and the frames after it do not ask the
/// record about its state again.
#[test]
fn the_dot_comes_by_itself() {
    let mut w = named(&NAMES, 0);
    let tab = w.app.geo.doc_tab_rects[0];
    w.idle(5);
    let again = |w: &mut Win| {
        let raw = next_input(&w.ctx, Vec2::new(1320.0, 860.0), vec![]);
        w.ctx.run(raw, |ctx| w.app.frame_ui(ctx)).viewport_output[&egui::ViewportId::ROOT].repaint_delay.is_zero()
    };
    assert!(!again(&mut w), "at rest");
    w.app.active_doc_mut().unwrap().osc.analog[1].primary = 1234.0;
    assert!(!w.app.docs[0].set.modified, "the frame finds the change");
    let asked = again(&mut w);
    assert!(w.app.docs[0].set.modified);
    assert!(asked, "one more frame is asked for");
    assert_eq!(dots(&mut w, tab).len(), 1);
    let prints = w.app.setfile.prints;
    w.idle(5);
    assert_eq!(w.app.setfile.prints, prints);
    assert!(!again(&mut w), "and no more");
    while !w.app.docs.is_empty() {
        w.app.close_doc_now(0);
    }
    w.idle(5);
    assert!(!again(&mut w), "nor with no record");
}

/// Tabs that do not fit at their names' widths: every one is there while there are 80 for it, the front one with its ✕; the
/// others give the room of theirs to the name, and a press at their right end brings them to the front.
#[test]
fn a_narrow_tab_has_no_cross_but_the_front_one() {
    let names: Vec<String> = (0..14).map(|k| format!("a_long_name_of_a_record_{k}.cfg")).collect();
    let mut w = named(&names.iter().map(String::as_str).collect::<Vec<_>>(), 3);
    let tabs = w.app.geo.doc_tab_rects.clone();
    assert!(tabs.iter().all(|r| (80.0..110.0).contains(&r.width())), "{tabs:?}");
    let crosses = |w: &mut Win, r: Rect| shapes_in(w, r).iter().filter(|s| matches!(s, egui::Shape::LineSegment { points: [a, b], .. } if a.x != b.x && a.y != b.y)).count();
    for (k, r) in tabs.iter().enumerate() {
        assert_eq!(crosses(&mut w, *r), if k == 3 { 2 } else { 0 }, "tab {k}");
    }
    let at = Pos2::new(tabs[5].right() - 18.5, tabs[5].center().y);
    w.press(egui::PointerButton::Primary, at, at);
    assert_eq!((w.app.docs.len(), w.app.active), (14, Some(5)));
}

/// The name is shrunk to 85 % and then cut with "…" in the tab's room; a short name is untouched.
#[test]
fn a_record_name_fits_its_tab_or_is_cut() {
    let ctx = egui::Context::default();
    ctx.set_fonts(app_fonts());
    let _ = ctx.run(Default::default(), |_| {});
    let measure = |t: &str, size: f32| ctx.fonts(|f| f.layout_no_wrap(t.to_owned(), egui::FontId::proportional(size), egui::Color32::BLACK).size().x);
    let room = 123.0;
    let short = tab_name_fit(&ctx, "demo.cfg", 12.0, room);
    assert_eq!((short.text.as_str(), short.size, short.cut), ("demo.cfg", 12.0, false));
    // A little too wide: it shrinks and shows whole.
    let mut name = String::from("a_record_");
    while measure(&name, 12.0) <= room {
        name.push('x');
    }
    let name = name.as_str();
    let w12 = measure(name, 12.0);
    assert!(w12 > room && w12 < room / 0.9, "the sample is a little too wide: {w12} in {room}");
    let shrunk = tab_name_fit(&ctx, name, 12.0, room);
    assert!(!shrunk.cut && shrunk.size < 12.0 && shrunk.size >= 12.0 * 0.85, "{shrunk:?}");
    assert!(measure(&shrunk.text, shrunk.size) <= room);
    // Far too wide: cut with "…" at 85 %, and it fits.
    let long = "a_very_long_record_name_of_a_substation_fault_2026-12-09.cfg";
    let cut = tab_name_fit(&ctx, long, 12.0, room);
    assert!(cut.cut && cut.text.ends_with('…') && (cut.size - 12.0 * 0.85).abs() < 1e-3, "{cut:?}");
    assert!(measure(&cut.text, cut.size) <= room && cut.text.len() < long.len());
}

/// The tooltip of a tab shows the record's full name when the name is cut, and nothing when it is not.
#[test]
fn a_cut_record_name_is_the_tabs_tooltip() {
    let long = "a_very_long_record_name_of_a_substation_fault_2026-12-09.cfg";
    let mut w = Win::over(demo(&[app::Command::Demo]));
    w.idle(3);
    w.app.docs[1].path = Some(std::path::PathBuf::from(long));
    w.idle(2);
    let texts = |w: &mut Win, at: Pos2| {
        w.run(vec![egui::Event::PointerMoved(at)]);
        w.idle(14);
        let raw = next_input(&w.ctx, Vec2::new(1320.0, 860.0), vec![]);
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
    let mut w = Win::over(demo(&[app::Command::Demo]));
    w.idle(3);
    let active = w.app.active.unwrap();
    w.app.docs[active].path = Some(std::path::PathBuf::from(long));
    w.idle(2);
    let r = w.app.geo.doc_tab_rects[active];
    let at = Pos2::new(r.right() - 13.0, r.center().y);
    w.run(vec![egui::Event::PointerMoved(at)]);
    w.idle(14);
    let raw = next_input(&w.ctx, Vec2::new(1320.0, 860.0), vec![]);
    let out = w.ctx.run(raw, |ctx| w.app.frame_ui(ctx));
    let texts: Vec<String> = out.shapes.iter().filter_map(|s| if let egui::Shape::Text(t) = &s.shape { Some(t.galley.text().to_string()) } else { None }).collect();
    assert!(texts.iter().any(|t| *t == i18n::tr("tab-close")), "the close tooltip: {texts:?}");
    assert!(!texts.iter().any(|t| t == long), "not the name: {texts:?}");
}

/// The close button of the active tab closes its record; a press on another tab activates it, a drag swaps (above).
#[test]
fn the_active_tabs_close_button_closes_it() {
    use egui::PointerButton::Primary;
    let mut w = Win::over(demo(&[app::Command::Demo]));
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
        let raw = next_input(&w.ctx, Vec2::new(1320.0, 860.0), vec![]);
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
    let mut w = Win::over(demo(&[app::Command::Demo]));
    w.idle(3);
    let serials = |w: &Win| w.app.docs.iter().map(|d| d.serial).collect::<Vec<_>>();
    let before = serials(&w);
    assert_eq!(w.app.geo.doc_tab_rects.len(), 2);
    let ev = |pos, pressed| event::primary(pos, pressed);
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
    let mut w = Win::over(demo(&[app::Command::Demo]));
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
    let mut w = Win::over(demo(&[app::Command::Demo]));
    w.idle(3);
    let first = w.app.active.unwrap();
    let other = 1 - first;
    let tab = w.app.geo.doc_tab_rects[other].center();
    let (_, client) = w.app.geo.view_rects.expect("the view was drawn");
    let d = &w.app.docs[first];
    let rows = lanes::lane_layout(d);
    let pps = oscgeom::px_per_sample() * d.xscale.unwrap();
    let plot = Pos2::new(client.left() + w.app.geo.view_left + (60.0 * pps).trunc() as f32, client.top() + rows[0].h / 2.0);
    let d = &mut w.app.docs[first];
    (d.v_shown[0], d.main_cursor) = (true, d.first + 60);
    w.idle(1);
    let ev = |button, pos, pressed| event::button(pos, button, pressed);
    w.run(vec![egui::Event::PointerMoved(plot)]);
    w.run(vec![ev(Primary, plot, true)]);
    w.run(vec![egui::Event::PointerMoved(plot + Vec2::new(10.0, 10.0))]);
    assert!(w.app.drags.vizir_drag.is_some(), "a visor's drag is under way");
    w.run(vec![egui::Event::PointerMoved(tab)]);
    w.run(vec![ev(Secondary, tab, true)]);
    w.run(vec![ev(Secondary, tab, false)]);
    w.idle(2);
    assert_eq!(w.app.active, Some(first), "the right-click did not switch the tab mid-drag");
    w.run(vec![ev(Primary, tab, false)]);
    w.idle(2);
    assert!(w.app.drags.vizir_drag.is_none(), "the release ended the drag");
    w.press(Secondary, tab, tab);
    assert_eq!(w.app.active, Some(other), "without a drag the right-click switches");
}
