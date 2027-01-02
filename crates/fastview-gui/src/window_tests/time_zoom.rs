//! The stretch of time selected by Ctrl + the right button (#358) in the whole window: tab groups, the merge bar, the keys and
//! the dialogs.

use super::*;
use egui::{Modifiers, PointerButton::Secondary};

/// A point of the plot of the view at `at` of the active document's window, a part of its width and of its first lane's height in.
fn in_plot(w: &Win, x: f32) -> Pos2 {
    let (_, client) = w.app.geo.view_rects.expect("the view was drawn");
    let left = client.left() + w.app.geo.view_left;
    let h = lanes::lane_layout(w.app.active_doc().unwrap())[0].h;
    Pos2::new((left + (client.right() - left) * x).round(), client.top() + h / 2.0)
}

fn right(pos: Pos2, pressed: bool) -> Vec<egui::Event> {
    vec![egui::Event::PointerMoved(pos), event::button_mod(pos, Secondary, pressed, Modifiers::CTRL)]
}

/// Ctrl and the right button pressed at `from`, the pointer moved to `to`, all still held.
fn take(w: &mut Win, from: Pos2, to: Pos2) {
    w.held = Modifiers::CTRL;
    w.run(vec![egui::Event::PointerMoved(from)]);
    w.run(right(from, true));
    w.run(vec![egui::Event::PointerMoved(from + (to - from) / 2.0)]);
    w.run(vec![egui::Event::PointerMoved(to)]);
}

fn let_go(w: &mut Win, at: Pos2) {
    w.run(right(at, false));
    w.held = Modifiers::NONE;
    w.idle(2);
}

fn views(w: &Win) -> Vec<(usize, Option<f64>, usize, [bool; 3])> {
    w.app.docs.iter().map(|d| (d.first, d.xscale, d.aux_cursor, d.v_shown)).collect()
}

/// With two tab groups the drag is its own record's, in the active group and in the other one, whose record it brings to the front;
/// the record beside it stays as it is, also when the button goes up over it.
#[test]
fn it_is_its_own_groups_record_that_is_zoomed() {
    for press_left in [false, true] {
        for over_other in [false, true] {
            let case = format!("left {press_left}, let go over the other {over_other}");
            let mut w = Win::new();
            w.app.dispatch(app::Command::Demo);
            w.idle(2);
            w.app.new_group_after(1, 0, true);
            w.idle(3);
            let a = w.app.docs.iter().position(|d| d.mdi_group == usize::from(!press_left)).unwrap();
            let other = 1 - a;
            w.app.active = Some(a);
            w.app.touch_front();
            w.idle(2);
            let (from, mut to) = (in_plot(&w, 0.3), in_plot(&w, 0.7));
            if over_other {
                to = w.app.geo.mdi_rects[usize::from(press_left)].center();
            }
            // From the other group's view: the press activates this one.
            w.app.active = Some(other);
            w.app.touch_front();
            w.idle(2);
            let before = views(&w);
            take(&mut w, from, to);
            assert_eq!(w.app.active, Some(a), "{case}");
            let_go(&mut w, to);
            let after = views(&w);
            assert_eq!(after[other], before[other], "{case}");
            assert!(after[a].1 > before[a].1, "{case}: {after:?} from {before:?}");
            assert_eq!((after[a].2, after[a].3), (before[a].2, before[a].3), "{case}: В2 stays");
            assert!(w.app.lane_menu.is_none() && !w.app.drags.under_way(), "{case}");
        }
    }
}

/// With a pasted lane and the merge bar over the lanes: the stretch is selected on it too, and the button may go up over the bar.
#[test]
fn it_works_under_the_merge_bar() {
    let mut w = Win::new();
    let ai = w.app.active.unwrap();
    w.app.docs[ai].selection = [app::ChanKey::Analog(0)].into();
    w.app.copy_channels_for_merge();
    w.app.paste_channels_for_merge();
    w.idle(3);
    let bar = w.app.merge.as_ref().and_then(|m| m.close).expect("the bar is shown").center();
    let before = views(&w);
    let (from, to) = (in_plot(&w, 0.3), Pos2::new(in_plot(&w, 0.5).x, bar.y));
    take(&mut w, from, to);
    let_go(&mut w, to);
    assert!(views(&w)[ai].1 > before[ai].1);
    assert!(w.app.merge.is_some() && !w.app.docs[ai].pending.is_empty(), "nothing merged, nothing undone");
}

/// Ctrl + Z during the drag undoes, and nothing is zoomed; nor with a dialog opened during it.
#[test]
fn an_undo_by_the_key_and_a_dialog_end_it() {
    for case in ["undo", "dialog"] {
        let mut w = Win::new();
        let serial = w.app.active_doc().unwrap().serial;
        w.app.lane_step(serial, |d| d.set_lane_heights(&[vec![app::ChanKey::Analog(0)]], 150.0));
        w.idle(2);
        let before = views(&w);
        let (from, to) = (in_plot(&w, 0.3), in_plot(&w, 0.7));
        take(&mut w, from, to);
        assert!(w.app.drags.under_way(), "{case}");
        match case {
            "undo" => {
                w.run(vec![event::key_mod(egui::Key::Z, Modifiers::CTRL)]);
                assert!(w.app.active_doc().unwrap().undo.is_empty(), "undone");
            }
            _ => w.app.slots.show_about = true,
        }
        w.idle(2);
        assert!(!w.app.drags.under_way(), "{case}");
        let_go(&mut w, to);
        assert_eq!(views(&w), before, "{case}");
        assert!(w.app.lane_menu.is_none(), "{case}");
    }
}
