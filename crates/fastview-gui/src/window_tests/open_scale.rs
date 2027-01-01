//! The horizontal scale a record opens with, and how it follows a pane that was too narrow for one (#620).

use super::*;

/// A window's width that leaves the documents a plot of some tens of pixels.
const NARROW: f32 = 460.0;

/// The window `width` wide and as high as the whole screen, no record in it yet.
fn empty(width: f32) -> Win {
    let mut w = Win::over(App::new());
    w.app.dock.docks = docking::Docks::one_group();
    w.size = Vec2::new(width, 900.0);
    w.idle(3);
    w
}

/// The demo record opened in the window as it is, and drawn.
fn open(w: &mut Win) {
    w.app.dispatch(app::Command::Demo);
    w.idle(2);
}

/// The demo record opened in a narrow pane.
fn narrow() -> Win {
    let mut w = empty(NARROW);
    open(&mut w);
    w
}

/// The window `width` wide for a second.
fn widen(w: &mut Win, width: f32) {
    w.size.x = width;
    w.idle(20);
}

/// The active view's plot width, and the width of its whole record at its scale.
fn plot_and_record(w: &Win) -> (f32, f32) {
    let (_, client) = w.app.geo.view_rects.expect("the view was drawn");
    let d = w.app.active_doc().expect("a record");
    let record = d.osc.sample_count() as f64 * oscgeom::px_per_sample() * d.xscale.expect("laid out");
    (client.width() - w.app.geo.view_left, record as f32)
}

fn scale(w: &Win) -> f64 {
    w.app.active_doc().unwrap().xscale.unwrap()
}

/// #620: a record opened in a narrow pane fills it, and fills the pane once that is made wide, as one opened there does.
#[test]
fn a_record_opened_in_a_narrow_pane_fills_it_when_it_is_widened() {
    let wide = {
        let mut w = empty(1900.0);
        open(&mut w);
        scale(&w)
    };
    let mut w = narrow();
    let (plot, record) = plot_and_record(&w);
    assert!(plot > 20.0 && plot < 300.0, "the pane is narrow: {plot}");
    assert!(record >= plot, "the record fills the narrow pane: {record} of {plot} px");
    widen(&mut w, 1900.0);
    let (plot, record) = plot_and_record(&w);
    assert!(record >= 0.9 * plot, "the record fills the widened pane: {record} of {plot} px");
    assert_eq!(scale(&w), wide, "as opened in the wide one");
}

/// #620: while the pane is being widened step by step the scale goes with it, and the width it is left at counts, not the
/// first one that would do; after that it is an opened record's scale like any other.
#[test]
fn the_scale_follows_a_slow_widening_and_then_stays() {
    let wide = {
        let mut w = empty(1900.0);
        open(&mut w);
        scale(&w)
    };
    let mut w = narrow();
    for x in (500..=1900).step_by(100) {
        w.size.x = x as f32;
        w.idle(2);
    }
    assert_eq!(scale(&w), wide);
    w.idle(20);
    assert_eq!(w.app.active_doc().unwrap().open_fit, None, "settled");
    widen(&mut w, 900.0);
    assert_eq!(scale(&w), wide, "a narrower window later changes nothing");
    widen(&mut w, 1900.0);
    assert_eq!(scale(&w), wide);
}

/// #620: with a button held (the divider of a pane dragged) the scale does not settle, however long the drag rests.
#[test]
fn a_rest_in_the_drag_settles_nothing() {
    let mut w = narrow();
    let at = egui::pos2(300.0, 890.0);
    w.frame(vec![egui::Event::PointerMoved(at), event::primary(at, true)]);
    widen(&mut w, 1100.0);
    assert!(w.app.active_doc().unwrap().open_fit.is_some(), "the button is down");
    widen(&mut w, 1900.0);
    w.frame(vec![event::primary(at, false)]);
    w.idle(2);
    assert_eq!(w.app.active_doc().unwrap().open_fit, None, "let go at a usable width");
    let (plot, record) = plot_and_record(&w);
    assert!(record >= 0.9 * plot, "{record} of {plot} px");
}

/// #620: a zoom or a scroll in the narrow pane is the user's view: widening the pane leaves it, also when the zoom was
/// taken back.
#[test]
fn a_zoomed_or_scrolled_view_is_left_as_it_is() {
    let mut w = narrow();
    w.app.dispatch(app::Command::ZoomX(true));
    w.idle(2);
    let zoomed = scale(&w);
    widen(&mut w, 1900.0);
    assert_eq!(scale(&w), zoomed, "zoomed");

    let mut w = narrow();
    let opened = scale(&w);
    w.app.dispatch(app::Command::ZoomX(true));
    w.idle(2);
    w.app.dispatch(app::Command::ZoomX(false));
    w.idle(2);
    assert_eq!(scale(&w), opened, "in and out");
    widen(&mut w, 1900.0);
    assert_eq!(scale(&w), opened, "zoomed in and out");

    let mut w = narrow();
    w.app.active_doc_mut().unwrap().first = 3;
    w.idle(1);
    assert_eq!(w.app.active_doc().unwrap().first, 3, "there is something to scroll");
    widen(&mut w, 1900.0);
    assert_eq!(scale(&w), opened, "scrolled");
}

/// The scale a record's settings hold is the one it opens with in any pane, and a wide pane's scale is settled at once.
#[test]
fn a_stored_scale_and_a_wide_pane_follow_nothing() {
    let mut w = empty(NARROW);
    w.app.dispatch(app::Command::Demo);
    w.app.active_doc_mut().unwrap().xscale = Some(0.125);
    w.idle(2);
    widen(&mut w, 1900.0);
    assert_eq!(scale(&w), 0.125);

    let mut w = empty(1900.0);
    open(&mut w);
    assert_eq!(w.app.active_doc().unwrap().open_fit, None);
}

/// #620: a record opened while its pane is squeezed beside another tab group, or not shown at all behind another
/// record's tab, fills the pane once it is wide.
#[test]
fn a_record_opened_beside_another_group_fills_its_pane_when_shown() {
    // Two groups in a narrow window, the second record in the right one.
    let mut w = narrow();
    w.app.dispatch(app::Command::Demo);
    w.app.new_group_after(1, 0, true);
    w.idle(2);
    widen(&mut w, 1900.0);
    for i in 0..2 {
        w.app.active = Some(i);
        w.idle(2);
        let (plot, record) = plot_and_record(&w);
        assert!(plot > 300.0 && record >= 0.9 * plot, "group {i}: {record} of {plot} px");
    }
    // Opened behind another record's tab, the window narrow: first drawn after it was widened.
    let mut w = narrow();
    w.app.dispatch(app::Command::Demo);
    w.app.active = Some(0);
    w.idle(3);
    assert_eq!(w.app.docs[1].xscale, None, "not drawn yet");
    widen(&mut w, 1900.0);
    w.app.active = Some(1);
    w.idle(2);
    let (plot, record) = plot_and_record(&w);
    assert!(record >= 0.9 * plot, "{record} of {plot} px");
}

/// The delay after which the frame asks for the next one.
fn next_frame(w: &mut Win) -> std::time::Duration {
    let raw = next_input(&w.ctx, w.size, vec![]);
    let out = w.ctx.run(raw, |ctx| w.app.frame_ui(ctx));
    out.viewport_output[&egui::ViewportId::ROOT].repaint_delay
}

/// #620: a usable width that has stood its time is settled also when nothing was drawn meanwhile: the window widened, left
/// at rest and narrowed again at one stroke (Win+arrow) keeps the scale.
#[test]
fn a_width_at_rest_is_settled_without_a_frame_in_between() {
    let mut w = narrow();
    w.size.x = 1900.0;
    w.idle(1);
    let wide = scale(&w);
    // Ten seconds without a frame, then the half of the screen.
    w.t += 10.0;
    w.size.x = 950.0;
    w.idle(1);
    assert_eq!((scale(&w), w.app.active_doc().unwrap().open_fit), (wide, None));
}

/// #620: while the width has yet to stand its time the frame asks for one at the end of it; once settled, and while the
/// pane is too narrow to settle at all, for none.
#[test]
fn a_frame_is_asked_for_until_the_scale_is_settled() {
    let calm = |w: &mut Win| (0..80).map(|_| next_frame(w)).last().unwrap();
    let mut w = narrow();
    let none = calm(&mut w);
    assert!(none > std::time::Duration::from_secs(1), "narrow and at rest: {none:?}");
    w.size.x = 1900.0;
    w.idle(3);
    let wait = next_frame(&mut w);
    assert!(wait <= std::time::Duration::from_millis(500), "{wait:?}");
    assert!(w.app.active_doc().unwrap().open_fit.is_some(), "not settled yet");
    let none = calm(&mut w);
    assert!(none > std::time::Duration::from_secs(1), "settled: {none:?}");
    assert_eq!(w.app.active_doc().unwrap().open_fit, None);
}

/// #665: while each frame takes longer than a width has to stand, the edge of the window on the move (no button is held for
/// the program then) goes on being followed: a width has stood from the end of the frame that took it.
#[test]
fn slow_frames_do_not_settle_a_width_on_the_move() {
    let wide = {
        let mut w = empty(1900.0);
        open(&mut w);
        scale(&w)
    };
    let mut w = narrow();
    let slow = |w: &mut Win| {
        w.idle(1);
        w.app.frame_took(0.7);
        w.t += 0.7;
    };
    for x in [800.0, 1000.0, 1300.0, 1900.0] {
        w.size.x = x;
        slow(&mut w);
        assert!(w.app.active_doc().unwrap().open_fit.is_some(), "settled by the frame after the one {x} wide");
    }
    assert_eq!(scale(&w), wide);
    // At rest: the frame at once after it has stood no time yet, the one after that the whole of this slow frame.
    slow(&mut w);
    assert!(w.app.active_doc().unwrap().open_fit.is_some(), "no time has passed since the frame's end");
    slow(&mut w);
    assert_eq!((scale(&w), w.app.active_doc().unwrap().open_fit), (wide, None));
}

/// The settings file of the demo record at the scale `x`.
fn settings_of_scale(name: &str, x: f64) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("castor-open-scale-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("one.set");
    std::fs::write(&file, fvb_core::settree::utf16le_crlf(&format!("<settings><category name=\"View\" XScale=\"{x}\"/></settings>"))).unwrap();
    file
}

/// #620: a scale read from a settings file is the user's, also when it is the very one the narrow pane gave.
#[test]
fn a_loaded_scale_equal_to_the_narrow_one_stays() {
    let mut w = narrow();
    let opened = scale(&w);
    let file = settings_of_scale("same", opened);
    w.app.load_settings_from(0, &file);
    w.idle(2);
    assert_eq!(scale(&w), opened);
    widen(&mut w, 1900.0);
    assert_eq!(scale(&w), opened);
    let _ = std::fs::remove_dir_all(file.parent().unwrap());
}

/// #620: a settings load made in the narrow pane and undone after it was widened leaves the record following the pane
/// again, not squeezed for good; scrolled in between or not.
#[test]
fn an_undone_settings_load_goes_on_following_the_pane() {
    for first in [0, 3] {
        let mut w = narrow();
        let file = settings_of_scale("undo", 0.5);
        w.app.load_settings_from(0, &file);
        w.idle(2);
        assert_eq!(scale(&w), 0.5);
        widen(&mut w, 1900.0);
        w.app.active_doc_mut().unwrap().first = first;
        w.idle(2);
        w.app.dispatch(app::Command::Undo);
        w.idle(2);
        let (plot, record) = plot_and_record(&w);
        assert!(scale(&w) != 0.5 && record >= 0.9 * plot, "first {first}: {record} of {plot} px");
        let _ = std::fs::remove_dir_all(file.parent().unwrap());
    }
}

/// #620: a change of the record's times in the narrow pane (a merge at another rate) scales the view with it; that is not
/// the user's zoom, and the record goes on following the pane.
#[test]
fn a_change_of_the_times_goes_on_following_the_pane() {
    let mut w = narrow();
    let opened = scale(&w);
    w.app.active_doc_mut().unwrap().carry_places(|k| k, 0.5, None);
    w.idle(2);
    assert_eq!(scale(&w), opened / 2.0);
    widen(&mut w, 1900.0);
    let (plot, record) = plot_and_record(&w);
    assert!(record >= 0.9 * plot, "{record} of {plot} px");
}
