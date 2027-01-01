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
    assert_eq!(message(&mut w), "Відкривається: held.cfg, held.cfg…");
    let p = w.app.loading[1].progress.clone();
    p.total.store(3000, Relaxed);
    p.pos.store(26, Relaxed);
    assert_eq!(message(&mut w), "Відкривається: held.cfg, held.cfg… 10 %");
    i18n::set_language("en");
    assert_eq!(message(&mut w), "Opening: held.cfg, held.cfg… 10%");
    i18n::set_language("uk");
    drop((held, second));
    w.idle(1);
    assert_eq!(message(&mut w), "Готово");
}

/// #621: an open that fails ends in its box and «Готово»; an older message does not come back.
#[test]
fn after_an_error_the_status_bar_is_ready_again() {
    let _l = i18n::isolate();
    let mut w = Win::new();
    w.app.status = "Експортовано".into();
    assert_eq!(message(&mut w), "Експортовано");
    w.app.load_comtrade_path(std::path::Path::new("no-such-record.cfg"));
    assert!(w.app.status_message().starts_with("Відкривається: no-such-record.cfg…"), "{}", w.app.status_message());
    for _ in 0..1000 {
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
