//! #534: Ctrl+A selects the visible channels of a kind, Ctrl+Shift+A those of one quantity and sort. #644: Delete.

use super::*;
use crate::app::{ChanKey, CopyFocus, Doc, ValueMode};
use eframe::egui::{Key, Modifiers};
use std::collections::BTreeSet;

const UA: ChanKey = ChanKey::Analog(0);
/// In kilovolts.
const UB: ChanKey = ChanKey::Analog(1);
const IA: ChanKey = ChanKey::Analog(2);
const IB: ChanKey = ChanKey::Analog(3);
/// A level in volts: an RMS trace the record holds as a channel.
const URMS: ChanKey = ChanKey::Analog(4);
/// A direct current.
const IDC: ChanKey = ChanKey::Analog(5);
const D: [ChanKey; 3] = [ChanKey::Digital(0), ChanKey::Digital(1), ChanKey::Digital(2)];
/// `Rms: (Ua)`, in volts.
const F_RMS: ChanKey = ChanKey::Computed(0);
/// `Ua*2`, in volts.
const F_WAVE: ChanKey = ChanKey::Computed(1);
const ANALOG: [ChanKey; 8] = [UA, UB, IA, IB, URMS, IDC, F_RMS, F_WAVE];

/// A synthetic record of a second at 50 Hz and 1000 samples a second.
fn app() -> App {
    let names = [("Ua", "V"), ("Ub", "kV"), ("Ia", "A"), ("Ib", "A"), ("Urms", "V"), ("Idc", "A")];
    let mut cfg = "Synthetic,1,1999\r\n9,6A,3D\r\n".to_string();
    for (k, (name, unit)) in names.iter().enumerate() {
        cfg += &format!("{},{name},,,{unit},0.01,0,0,-99999,99999,1,1,S\r\n", k + 1);
    }
    for k in 1..=3 {
        cfg += &format!("{k},D{k},,,0\r\n");
    }
    cfg += "50\r\n1\r\n1000,1000\r\n01/01/2024,00:00:00.000000\r\n01/01/2024,00:00:00.000000\r\nASCII\r\n1\r\n";
    let mut dat = String::new();
    for n in 0..1000 {
        let s = (std::f64::consts::TAU * 0.05 * n as f64).sin();
        let level = 5000 + (n % 7);
        dat += &format!("{},{},{v},{v},{v},{v},{level},{level},0,1,0\r\n", n + 1, n * 1000, v = (4000.0 * s).round());
    }
    let osc = fvb_core::comtrade::parse(&cfg, dat.as_bytes()).expect("the synthetic record");
    let mut app = App::new();
    app.add_doc(Doc::new(osc, "keys".into()));
    app.append_computed(&[("Rms Ua".into(), "Rms: (Ua)".into()), ("Twice Ua".into(), "Ua*2".into())]).unwrap();
    for c in app.docs[0].computed.iter_mut() {
        c.unit = "V".into();
    }
    app
}

fn win() -> Win {
    let mut w = Win::over(app());
    w.idle(3);
    w
}

fn doc(w: &mut Win) -> &mut Doc {
    w.app.active_doc_mut().unwrap()
}

fn set(keys: &[ChanKey]) -> BTreeSet<ChanKey> {
    keys.iter().copied().collect()
}

fn press(w: &mut Win, shift: bool) {
    let m = Modifiers { shift, ..Modifiers::COMMAND };
    w.frame_mod(vec![event::key_mod(Key::A, m)], m);
    w.idle(1);
}

/// `keys` selected, then Ctrl+A.
fn ctrl_a(w: &mut Win, keys: &[ChanKey]) -> BTreeSet<ChanKey> {
    doc(w).selection = set(keys);
    press(w, false);
    doc(w).selection.clone()
}

/// `keys` selected, then Ctrl+Shift+A.
fn ctrl_shift_a(w: &mut Win, keys: &[ChanKey]) -> BTreeSet<ChanKey> {
    doc(w).selection = set(keys);
    press(w, true);
    doc(w).selection.clone()
}

#[test]
fn ctrl_a_selects_the_visible_channels_of_the_selected_kind() {
    let mut w = win();
    assert_eq!(ctrl_a(&mut w, &[]), set(&ANALOG), "nothing selected: analog");
    assert_eq!(ctrl_a(&mut w, &[IA]), set(&ANALOG));
    assert_eq!(ctrl_a(&mut w, &[D[1]]), set(&D), "a discrete one: the discrete ones");
    doc(&mut w).chans[3].visible = false;
    doc(&mut w).computed[1].visible = false;
    doc(&mut w).digital_visible[2] = false;
    assert_eq!(ctrl_a(&mut w, &[]), set(&[UA, UB, IA, URMS, IDC, F_RMS]), "hidden ones are left out");
    assert_eq!(ctrl_a(&mut w, &[D[0]]), set(&D[..2]));
}

#[test]
fn with_both_kinds_selected_the_anchor_decides() {
    let mut w = win();
    doc(&mut w).sel_anchor = Some(D[0]);
    assert_eq!(ctrl_a(&mut w, &[UA, D[0]]), set(&D));
    doc(&mut w).sel_anchor = Some(UA);
    assert_eq!(ctrl_a(&mut w, &[UA, D[0]]), set(&ANALOG));
    doc(&mut w).sel_anchor = None;
    assert_eq!(ctrl_a(&mut w, &[UA, D[0]]), set(&ANALOG), "no anchor: analog");
}

#[test]
fn ctrl_shift_a_selects_one_quantity_and_one_sort() {
    let mut w = win();
    assert_eq!(ctrl_shift_a(&mut w, &[UA]), set(&[UA, UB, F_WAVE]), "voltage waves, V and kV one");
    assert_eq!(ctrl_shift_a(&mut w, &[URMS]), set(&[URMS, F_RMS]), "voltage values");
    assert_eq!(ctrl_shift_a(&mut w, &[IB]), set(&[IA, IB]));
    assert_eq!(ctrl_shift_a(&mut w, &[IDC]), set(&[IDC]));
    assert_eq!(ctrl_shift_a(&mut w, &[UA, IDC]), set(&[UA, UB, F_WAVE, IDC]), "several: the union");
    assert_eq!(ctrl_shift_a(&mut w, &[D[1]]), set(&D), "discrete: as Ctrl+A");
    assert_eq!(ctrl_shift_a(&mut w, &[]), set(&[]), "nothing to match");
    doc(&mut w).chans[1].visible = false;
    assert_eq!(ctrl_shift_a(&mut w, &[UA]), set(&[UA, F_WAVE]), "a hidden one is left out");
}

#[test]
fn a_channel_shown_as_rms_or_a_harmonic_is_a_value_and_one_in_adc_counts_keeps_its_quantity() {
    let mut w = win();
    doc(&mut w).chans[1].mode = ValueMode::Rms;
    assert_eq!(ctrl_shift_a(&mut w, &[URMS]), set(&[UB, URMS, F_RMS]));
    doc(&mut w).chans[1].mode = ValueMode::Instant;
    doc(&mut w).computed[1].mode = ValueMode::FirstHarmonic;
    assert_eq!(ctrl_shift_a(&mut w, &[URMS]), set(&[URMS, F_RMS, F_WAVE]));
    doc(&mut w).computed[1].mode = ValueMode::Instant;
    doc(&mut w).chans[0].adc_counts = true;
    assert_eq!(ctrl_shift_a(&mut w, &[UA]), set(&[UA, UB, F_WAVE]));
}

#[test]
fn the_sort_follows_the_samples_when_they_change() {
    let mut w = win();
    assert_eq!(ctrl_shift_a(&mut w, &[URMS]), set(&[URMS, F_RMS]));
    let wave = doc(&mut w).osc.analog[0].samples.clone();
    doc(&mut w).osc.analog[4].samples = wave;
    assert_eq!(ctrl_shift_a(&mut w, &[UA]), set(&[UA, UB, URMS, F_WAVE]));
}

#[test]
fn a_combined_lane_is_selected_whole() {
    let mut w = win();
    doc(&mut w).selection = set(&[UB, URMS]);
    assert!(doc(&mut w).combine_selected());
    w.idle(2);
    assert_eq!(ctrl_shift_a(&mut w, &[UA]), set(&[UA, UB, URMS, F_WAVE]), "one member matches");
    assert_eq!(ctrl_shift_a(&mut w, &[UB]), set(&[UA, UB, URMS, F_RMS, F_WAVE]), "the lane selected is both its sorts");
    assert_eq!(ctrl_a(&mut w, &[]), set(&ANALOG));
}

#[test]
fn the_anchor_is_left_for_a_shift_click() {
    let mut w = win();
    doc(&mut w).sel_anchor = Some(IA);
    ctrl_a(&mut w, &[IA]);
    assert_eq!(doc(&mut w).sel_anchor, Some(IA), "the last one clicked stays the anchor");
    ctrl_shift_a(&mut w, &[UA]);
    assert_eq!(doc(&mut w).sel_anchor, Some(UA), "else the first one selected");
    doc(&mut w).sel_anchor = None;
    ctrl_a(&mut w, &[D[2]]);
    assert_eq!(doc(&mut w).sel_anchor, Some(D[0]));
}

#[test]
fn a_shift_click_ranges_from_the_anchor_after_ctrl_a_over_a_combined_lane() {
    let mut w = win();
    doc(&mut w).selection = set(&[UA, UB]);
    assert!(doc(&mut w).combine_selected());
    w.idle(2);
    // Ua clicked, then Ub with Ctrl, before they were combined.
    doc(&mut w).sel_anchor = Some(UB);
    ctrl_a(&mut w, &[UA]);
    assert_eq!(doc(&mut w).sel_anchor, Some(UA), "the lane's first channel");
    let d = doc(&mut w);
    let order: Vec<ChanKey> = crate::lanes::lane_layout(d).iter().map(|r| r.key).collect();
    let (mut sel, mut anchor) = (d.selection.clone(), d.sel_anchor);
    crate::chansel::select_click(&mut sel, &mut anchor, &order, IB, crate::chansel::SelClick::Shift);
    assert!(sel.contains(&UA) && sel.contains(&IB), "{sel:?}");
}

#[test]
fn a_hidden_member_of_a_combined_lane_is_not_looked_for() {
    let mut w = win();
    doc(&mut w).selection = set(&[UB, URMS]);
    assert!(doc(&mut w).combine_selected());
    doc(&mut w).chans[1].visible = false;
    w.idle(2);
    assert_eq!(ctrl_shift_a(&mut w, &[URMS]), set(&[URMS, F_RMS]));
}

#[test]
fn a_series_refilled_in_its_place_is_read_again() {
    let mut w = win();
    let d = doc(&mut w);
    // A sine of 200 samples a period and its square, both zero at every 200th sample, the last one too.
    d.osc.analog[4].own_rate = 10_000.0;
    d.osc.analog[4].samples = (0..201_401).map(|k| (std::f64::consts::TAU * (k % 200) as f64 / 200.0).sin()).collect();
    let was = d.sort_of(URMS);
    let at = d.osc.analog[4].samples.as_ptr();
    d.osc.analog[4].samples.iter_mut().for_each(|v| *v *= *v);
    assert_eq!(at, d.osc.analog[4].samples.as_ptr(), "the same place");
    assert_eq!((was, d.sort_of(URMS)), (Some(fvb_core::wave::Sort::Wave), Some(fvb_core::wave::Sort::Value)));
}

#[test]
fn elsewhere_the_keys_keep_their_meaning() {
    let mut w = win();
    let untouched = |w: &mut Win, what: &str| {
        doc(w).selection = set(&[IA]);
        let n = doc(w).osc.analog.len();
        delete(w);
        assert_eq!(doc(w).osc.analog.len(), n, "{what}, Delete");
        for shift in [false, true] {
            press(w, shift);
            assert_eq!(doc(w).selection, set(&[IA]), "{what}, shift {shift}");
        }
    };
    for focus in [CopyFocus::Diagram(PaneId::VECTOR), CopyFocus::Grid(PaneId::CIRCLE), CopyFocus::Pane(PaneId::VECTOR), CopyFocus::Other] {
        w.app.chrome.copy_focus = focus;
        untouched(&mut w, &format!("{focus:?}"));
    }
    w.app.chrome.copy_focus = CopyFocus::View;
    w.app.drags.rename_edit = Some((crate::app::ChanKey::Analog(0), "Ua".into()));
    w.app.drags.rename_doc = Some(doc(&mut w).serial);
    w.app.drags.rename_seen = w.ctx.cumulative_pass_nr();
    w.idle(2);
    assert!(w.ctx.wants_keyboard_input(), "the name's field has the keyboard");
    untouched(&mut w, "a text field");
    w.app.drags.rename_edit = None;
    w.idle(2);
    w.app.slots.show_settings = true;
    w.idle(3);
    untouched(&mut w, "a dialog");
    w.app.slots.show_settings = false;
    w.idle(3);
    let ctx = w.ctx.clone();
    w.app.kt_menu(&ctx, true);
    w.idle(3);
    untouched(&mut w, "the File menu");
    w.app.kt_menu(&ctx, false);
    w.idle(3);
    w.app.chrome.status_menu = Some((Pos2::new(600.0, 840.0), w.ctx.cumulative_pass_nr()));
    w.idle(2);
    assert!(w.app.chrome.status_menu.is_some(), "the status bar's menu is up");
    untouched(&mut w, "the status bar's menu");
    w.app.chrome.status_menu = None;
    w.idle(2);
    // With Alt, AltGr's Ctrl+Alt: not these keys.
    doc(&mut w).selection = set(&[IA]);
    let m = Modifiers { alt: true, ..Modifiers::COMMAND };
    w.frame_mod(vec![event::key_mod(Key::A, m)], m);
    assert_eq!(doc(&mut w).selection, set(&[IA]));
    press(&mut w, false);
    assert_eq!(doc(&mut w).selection, set(&ANALOG), "back in the view");
}

#[test]
fn the_keys_answer_on_a_long_record() {
    let mut w = win();
    let n = 1_000_000;
    let d = doc(&mut w);
    for c in d.osc.analog.iter_mut() {
        c.samples = (0..n).map(|k| (std::f64::consts::TAU * k as f64 / 200.0).sin()).collect();
    }
    let t = std::time::Instant::now();
    for i in 0..6 {
        d.sort_of(ChanKey::Analog(i));
    }
    let first = t.elapsed();
    let t = std::time::Instant::now();
    for i in 0..6 {
        d.sort_of(ChanKey::Analog(i));
    }
    let again = t.elapsed();
    println!("six channels of a million samples: {first:?}, again {again:?}");
    assert!(first < std::time::Duration::from_secs(2) && again < std::time::Duration::from_millis(20), "{first:?} {again:?}");
}

/// #357: an added time axis is no channel: neither key selects it, among the analog lanes, among the discrete rows or
/// selected before, and with an axis alone selected Ctrl+A takes the analog channels, Ctrl+Shift+A nothing.
#[test]
fn neither_key_selects_an_added_time_axis() {
    use crate::timeaxis::AxisZero;
    let mut w = win();
    let d = doc(&mut w);
    let mut add = |below: ChanKey| {
        d.selection = set(&[below]);
        ChanKey::Axis(d.add_axis("x", app::TimeUnit::Milli, AxisZero::Start, true))
    };
    let (upper, lower) = (add(UA), add(D[0]));
    assert_eq!(ctrl_a(&mut w, &[UA]), set(&ANALOG));
    assert_eq!(ctrl_a(&mut w, &[D[1]]), set(&D));
    assert_eq!(ctrl_a(&mut w, &[UA, upper, lower]), set(&ANALOG));
    assert_eq!(ctrl_a(&mut w, &[D[1], upper]), set(&D), "the axis is of no kind");
    assert_eq!(ctrl_a(&mut w, &[upper]), set(&ANALOG));
    assert_eq!(ctrl_shift_a(&mut w, &[IA]), set(&[IA, IB]));
    assert_eq!(ctrl_shift_a(&mut w, &[IA, upper, lower]), set(&[IA, IB]));
    assert_eq!(ctrl_shift_a(&mut w, &[D[1], lower]), set(&D));
    assert_eq!(ctrl_shift_a(&mut w, &[lower]), set(&[lower]), "nothing to look for");
    // The axis clicked last is no anchor of the channels chosen.
    doc(&mut w).sel_anchor = Some(lower);
    assert_eq!(ctrl_a(&mut w, &[D[1]]), set(&D));
    assert_eq!(doc(&mut w).sel_anchor, Some(D[0]));
}

fn delete(w: &mut Win) {
    w.run(vec![event::key(Key::Delete)]);
    w.run(vec![egui::Event::Key { key: Key::Delete, physical_key: None, pressed: false, repeat: false, modifiers: Modifiers::NONE }]);
    w.idle(1);
}

/// #644: Delete takes the selected mark; without one the selected channels, as the menu does: with the question about the ones
/// computed from them, one undo step. Nothing selected, nothing happens; held down, it acts once.
#[test]
fn delete_takes_the_selected_mark_or_the_selected_channels() {
    use crate::comments::{Comment, CommentKind};
    let mut w = win();
    let names = |w: &mut Win| doc(w).osc.analog.iter().map(|a| a.id.clone()).collect::<Vec<_>>();
    delete(&mut w);
    assert_eq!((names(&mut w).len(), doc(&mut w).undo.len()), (6, 0), "nothing selected");
    let d = doc(&mut w);
    d.comments = vec![Comment::new(CommentKind::Moment { pos: 30 }), Comment::new(CommentKind::Moment { pos: 60 })];
    (d.comment_hot, d.selection) = (Some(1), set(&[IB, IDC]));
    delete(&mut w);
    let d = doc(&mut w);
    assert!(d.comments.len() == 1 && matches!(d.comments[0].kind, CommentKind::Moment { pos: 30 }) && d.osc.analog.len() == 6, "the mark alone");
    delete(&mut w);
    assert_eq!(names(&mut w), ["Ua", "Ub", "Ia", "Urms"]);
    assert!(doc(&mut w).comments.len() == 1 && doc(&mut w).selection.is_empty());
    w.app.undo();
    assert_eq!(names(&mut w).len(), 6);
    // Two formulas are over Ua.
    doc(&mut w).selection = set(&[UA]);
    delete(&mut w);
    assert!(w.app.dlg.delete.is_some() && names(&mut w).len() == 6, "the question");
    w.app.answer_delete(Some(false));
    w.idle(2);
    assert_eq!((names(&mut w).len(), doc(&mut w).computed.len()), (5, 0));
    // The key repeated, with another key, in a drag.
    doc(&mut w).selection = set(&[ChanKey::Analog(0)]);
    let up = || egui::Event::Key { key: Key::Delete, physical_key: None, pressed: false, repeat: false, modifiers: Modifiers::NONE };
    for m in [Modifiers::SHIFT, Modifiers::COMMAND] {
        w.frame_mod(vec![event::key_mod(Key::Delete, m), up()], m);
    }
    w.app.drags.vizir_drag = Some(lanes::VizDrag::V(0));
    w.app.drags.drag_doc = Some(u64::MAX);
    w.run(vec![event::key(Key::Delete), up()]);
    w.app.drags.vizir_drag = None;
    assert_eq!(names(&mut w).len(), 5);
    w.run(vec![event::key(Key::Delete)]);
    assert_eq!(names(&mut w).len(), 4);
    doc(&mut w).selection = set(&[ChanKey::Analog(0)]);
    w.run(vec![event::key(Key::Delete)]);
    assert_eq!(names(&mut w).len(), 4, "the key is held");
}

/// A click on a channel in the panel makes it the selected thing, in place of a mark that the pointer has left.
#[test]
fn a_channel_clicked_is_what_delete_takes() {
    use crate::comments::{Comment, CommentKind};
    let mut w = win();
    let d = doc(&mut w);
    d.comments = vec![Comment::new(CommentKind::Moment { pos: 30 })];
    d.comment_hot = Some(0);
    w.idle(2);
    let (_, client) = w.app.geo.view_rects.expect("the view");
    let at = client.left_top() + Vec2::new(30.0, 40.0);
    w.press(egui::PointerButton::Primary, at, at);
    assert_eq!(doc(&mut w).selection, set(&[UA]));
    delete(&mut w);
    assert!(w.app.dlg.delete.is_some() && doc(&mut w).comments.len() == 1);
}
