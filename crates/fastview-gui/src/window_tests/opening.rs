//! What the window says while a record is being opened, and when that ends (#621).

use super::*;
use std::sync::atomic::Ordering::Relaxed;

/// The message at the right end of the status bar as the frame draws it.
fn message(w: &mut Win) -> String {
    w.idle(1);
    let bar = egui::containers::panel::PanelState::load(&w.ctx, egui::Id::new("status")).expect("the status bar").rect;
    let texts = w.shapes.iter().filter_map(|s| if let egui::Shape::Text(t) = &s.shape { Some((t.galley.text().to_string(), t.visual_bounding_rect())) } else { None });
    texts.filter(|(_, r)| bar.contains_rect(*r)).max_by(|a, b| a.1.right().total_cmp(&b.1.right())).expect("a message").0
}

/// #621: while a record is opened the status bar names it, with the percentage once the reader knows the size; «Готово»
/// comes back at the end, whatever was said before the open.
#[test]
fn the_status_bar_says_what_is_being_opened() {
    let _l = i18n::isolate();
    let mut w = Win::new();
    assert_eq!(message(&mut w), "Готово");
    let held = w.app.test_hold_loading();
    assert_eq!(message(&mut w), "Відкривається: held.cfg…", "the size not known yet");
    let p = w.app.loading[0].progress.clone();
    p.total.store(1000, Relaxed);
    p.pos.store(374, Relaxed);
    assert_eq!(message(&mut w), "Відкривається: held.cfg… 37 %");
    // A second one beside it: both names, the part of the two together.
    let second = w.app.test_hold_loading();
    assert_eq!(message(&mut w), "Відкривається: held.cfg, held.cfg… 37 %", "the second one's size not known yet");
    let p = w.app.loading[1].progress.clone();
    p.total.store(3000, Relaxed);
    p.pos.store(2000, Relaxed);
    assert_eq!(message(&mut w), "Відкривається: held.cfg, held.cfg… 59 %");
    i18n::set_language("en");
    assert_eq!(message(&mut w), "Opening: held.cfg, held.cfg… 59%");
    i18n::set_language("uk");
    drop((held, second));
    w.idle(1);
    assert_eq!(message(&mut w), "Готово");
}

/// A held open of `name`, `percent` of its data's `total` done.
fn hold(w: &mut Win, name: &str, percent: u64, total: u64) -> std::sync::mpsc::Sender<app::LoadResult> {
    let held = w.app.test_hold_loading();
    let l = w.app.loading.last_mut().unwrap();
    l.path = name.into();
    l.progress.total.store(total, Relaxed);
    l.progress.pos.store(total * percent / 100, Relaxed);
    held
}

/// #621: names too long for the bar are shortened, the percentage never: one file's name is cut, of several the first is
/// named with the number of the others; where no name fits the percentage stands alone.
#[test]
fn the_percentage_is_seen_whatever_the_names_are() {
    let _l = i18n::isolate();
    let mut w = Win::new();
    let long = format!("{}.cfg", "feeder_".repeat(60));
    let _a = hold(&mut w, &long, 59, 1000);
    let m = message(&mut w);
    assert!(m.starts_with("Відкривається: feeder_feeder_") && m.ends_with("… 59 %"), "{m}");
    let _b = hold(&mut w, "b.cfg", 59, 1000);
    let _c = hold(&mut w, "c.cfg", 59, 1000);
    let m = message(&mut w);
    assert!(m.starts_with("Відкривається: feeder_feeder_") && m.ends_with("… і ще 2… 59 %"), "{m}");
    w.app.loading[0].path = format!("{}.cfg", "a".repeat(40)).into();
    w.app.loading[1].path = format!("{}.cfg", "b".repeat(200)).into();
    assert_eq!(message(&mut w), format!("Відкривається: {}.cfg і ще 2… 59 %", "a".repeat(40)));
    // The five fields of the visors leave little room in a small window.
    w.app.active_doc_mut().unwrap().v_shown = [true; 3];
    let mut seen = Vec::new();
    for x in (900..=1320).step_by(20) {
        w.size.x = x as f32;
        w.idle(2);
        seen.push(message(&mut w));
    }
    assert!(seen.iter().filter(|m| m.contains("59") || m.contains("Відк")).all(|m| m.ends_with("59 %")), "{seen:?}");
}

/// #621, #665: the percentage of several files is that of all their data. A file done goes on counting; one added takes the
/// percentage back once, when its size is known, and from there it moves with the load: it does not stand at what the
/// first ones had.
#[test]
fn the_percentage_of_several_files_moves_with_their_load() {
    let _l = i18n::isolate();
    let mut w = Win::new();
    let a = hold(&mut w, "a.cfg", 90, 1000);
    assert_eq!(message(&mut w), "Відкривається: a.cfg… 90 %");
    let b = hold(&mut w, "b.cfg", 0, 0);
    assert_eq!(message(&mut w), "Відкривається: a.cfg, b.cfg… 90 %", "the second one's size not known yet");
    w.app.loading[1].progress.total.store(9000, Relaxed);
    assert_eq!(message(&mut w), "Відкривається: a.cfg, b.cfg… 9 %", "of the data of both");
    w.app.loading[1].progress.pos.store(1800, Relaxed);
    assert_eq!(message(&mut w), "Відкривається: a.cfg, b.cfg… 27 %");
    drop(a);
    w.idle(1);
    assert_eq!(message(&mut w), "Відкривається: b.cfg… 28 %", "the finished one counts as done");
    w.app.loading[0].progress.pos.store(4500, Relaxed);
    assert_eq!(message(&mut w), "Відкривається: b.cfg… 55 %");
    drop(b);
    w.idle(1);
    let _c = hold(&mut w, "c.cfg", 10, 1000);
    w.idle(1);
    assert_eq!(message(&mut w), "Відкривається: c.cfg… 10 %");
}

/// #621: a message that comes while a record is opened (an export's error) is shown at once for its four seconds, then the
/// progress again; at the end the message stands, and a second open does not take it away.
#[test]
fn a_message_during_an_open_is_shown_at_once() {
    let _l = i18n::isolate();
    let mut w = Win::new();
    let held = hold(&mut w, "a.cfg", 40, 1000);
    assert_eq!(message(&mut w), "Відкривається: a.cfg… 40 %");
    w.app.status = "Помилка експорту".into();
    assert_eq!(message(&mut w), "Помилка експорту");
    w.idle(60);
    assert_eq!(message(&mut w), "Помилка експорту");
    w.idle(25);
    assert_eq!(message(&mut w), "Відкривається: a.cfg… 40 %");
    w.app.load_comtrade_path(std::path::Path::new("no-such-record.cfg"));
    assert_eq!(w.app.status, "Помилка експорту");
    drop(held);
    for _ in crate::testkit::patience() {
        if w.app.loading.is_empty() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
        w.idle(1);
    }
    assert_eq!(message(&mut w), "Помилка експорту");
}

/// #621: an open that fails ends in its box and «Готово»; an older message does not come back.
#[test]
fn after_an_error_the_status_bar_is_ready_again() {
    let _l = i18n::isolate();
    let mut w = Win::new();
    w.app.status = "Експортовано".into();
    assert_eq!(message(&mut w), "Експортовано");
    w.app.load_comtrade_path(std::path::Path::new("no-such-record.cfg"));
    assert!(w.app.status.is_empty() && !w.app.loading.is_empty(), "the older message goes");
    for _ in crate::testkit::patience() {
        if w.app.loading.is_empty() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
        w.idle(1);
    }
    assert_eq!(w.app.dlg.alerts.len(), 1, "the error's box");
    assert_eq!(message(&mut w), "Готово");
}

/// #621: the frame that takes a finished record asks for another one: the panes of this one are drawn already, and with
/// the pointer at rest nothing else would show the record.
#[test]
fn a_finished_open_is_shown_without_an_input() {
    let mut w = Win::new();
    w.idle(60);
    let held = w.app.test_hold_loading();
    let delay = |w: &mut Win| {
        let raw = next_input(&w.ctx, w.size, vec![]);
        let out = w.ctx.run(raw, |ctx| w.app.frame_ui(ctx));
        out.viewport_output[&egui::ViewportId::ROOT].repaint_delay
    };
    for _ in 0..20 {
        delay(&mut w);
    }
    let waiting = delay(&mut w);
    assert!(waiting > std::time::Duration::ZERO && waiting <= std::time::Duration::from_millis(100), "looked at now and then: {waiting:?}");
    drop(held);
    assert_eq!(delay(&mut w), std::time::Duration::ZERO, "the frame after the end comes at once");
    assert!(w.app.loading.is_empty());
}
