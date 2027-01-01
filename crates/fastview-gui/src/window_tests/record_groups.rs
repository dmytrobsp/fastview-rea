//! What a press on a tab, its ✕ or the ▾ list does with several tab groups (#647): the record that is active, and the
//! order of the tabs.

use super::*;
use app::Command;
use egui::PointerButton::Primary;

/// A window over records named `r01.cfg` and on, the oscillogram alone; `groups` has how many of them stand in each tab
/// group, left to right. Serials count from 1. The record `active` is in front.
fn grouped(groups: &[usize], active: u64) -> Win {
    let n: usize = groups.iter().sum();
    let mut app = demo(&vec![Command::Demo; n - 1]);
    for p in [app::Pane::Circle, app::Pane::Differential, app::Pane::Vector, app::Pane::Frequency] {
        if app.pane_checked(p) {
            app.dispatch(Command::TogglePane(p));
        }
    }
    let of = groups.iter().enumerate().flat_map(|(g, &n)| vec![g; n]);
    for (d, g) in app.docs.iter_mut().zip(of) {
        (d.path, d.mdi_group) = (Some(name(d.serial).into()), g);
    }
    let mut w = Win::over(app);
    w.ctx.set_fonts(app_fonts());
    activate(&mut w, active);
    w
}

fn name(serial: u64) -> String {
    format!("r{serial:02}.cfg")
}

fn at(w: &Win, serial: u64) -> usize {
    w.app.doc_by_serial(serial).expect("the record is open")
}

fn activate(w: &mut Win, serial: u64) {
    let i = at(w, serial);
    w.app.dispatch(Command::ActivateDoc(i));
    w.idle(3);
}

fn active(w: &Win) -> Option<u64> {
    w.app.active_doc().map(|d| d.serial)
}

/// The records with their tab groups, in the order of the tabs.
fn tabs(w: &Win) -> Vec<(u64, usize)> {
    w.app.docs.iter().map(|d| (d.serial, d.mdi_group)).collect()
}

fn tab(w: &Win, serial: u64) -> Rect {
    w.app.geo.doc_tab_rects[at(w, serial)]
}

/// The middle of the ✕ of a tab.
fn cross(w: &Win, serial: u64) -> Pos2 {
    let r = tab(w, serial);
    Pos2::new(r.right() - 18.5, r.center().y)
}

/// The ✕ of a front tab pressed by the key: it has the keyboard, then Space.
fn cross_by_key(w: &mut Win, serial: u64) {
    w.ctx.memory_mut(|m| m.request_focus(egui::Id::new(("fv_doc_tab_close", serial))));
    w.idle(1);
    w.key(egui::Key::Space);
    w.idle(2);
}

/// The button pressed at `from`, the pointer taken to `to` in `steps`, the button let go there.
fn drag(w: &mut Win, from: Pos2, to: Pos2, steps: usize) {
    w.run(vec![egui::Event::PointerMoved(from)]);
    w.run(vec![event::primary(from, true)]);
    for k in 1..=steps {
        w.run(vec![egui::Event::PointerMoved(from + (to - from) * (k as f32 / steps as f32))]);
    }
    w.idle(2);
    w.run(vec![event::primary(to, false)]);
    w.idle(2);
}

/// `serial` picked in the ▾ list of its group, by the keys.
fn pick(w: &mut Win, serial: u64) {
    let g = w.app.docs[at(w, serial)].mdi_group;
    let mut names: Vec<u64> = tabs(w).into_iter().filter(|t| t.1 == g).map(|t| t.0).collect();
    names.sort();
    let b = w.app.geo.list_buttons[g].center();
    w.press(Primary, b, b);
    assert!(w.app.mdi.doc_list_open);
    for _ in 0..=names.iter().position(|&s| s == serial).unwrap() {
        w.key(egui::Key::ArrowDown);
    }
    w.key(egui::Key::Enter);
    w.idle(2);
    assert!(!w.app.mdi.doc_list_open);
}

/// A ✕ closes its record and changes nothing else, whichever group it is in, by the key and by the mouse; that of the active
/// record brings the tab after it.
#[test]
fn a_cross_leaves_the_active_record_active() {
    for groups in [&[2, 1][..], &[2, 2], &[1, 2], &[1, 1, 2], &[4]] {
        let n: usize = groups.iter().sum();
        for active_one in 1..=n as u64 {
            for closed in (1..=n as u64).filter(|&c| c != active_one) {
                for key in [false, true] {
                    let mut w = grouped(groups, active_one);
                    let what = format!("{groups:?}, {active_one} active, {closed} closed, by the key {key}");
                    if key {
                        // (Only a front tab's ✕ can have the keyboard.)
                        let g = w.app.docs[at(&w, closed)].mdi_group;
                        if w.app.group_front(g) != Some(at(&w, closed)) {
                            continue;
                        }
                        cross_by_key(&mut w, closed);
                    } else {
                        let p = cross(&w, closed);
                        w.run(vec![egui::Event::PointerMoved(p)]);
                        w.run(vec![event::primary(p, true)]);
                        w.idle(1);
                        assert_eq!(active(&w), Some(active_one), "{what}: at the press");
                        w.run(vec![event::primary(p, false)]);
                        w.idle(2);
                    }
                    assert!(w.app.doc_by_serial(closed).is_none(), "{what}: closed");
                    assert_eq!((w.app.docs.len(), active(&w)), (n - 1, Some(active_one)), "{what}");
                }
            }
        }
    }
    for key in [false, true] {
        let mut w = grouped(&[3, 1], 2);
        if key {
            cross_by_key(&mut w, 2);
        } else {
            let p = cross(&w, 2);
            w.press(Primary, p, p);
        }
        assert_eq!((tabs(&w), active(&w)), (vec![(1, 0), (3, 0), (4, 1)], Some(3)), "the active one closed, by the key {key}");
    }
}

/// A press on a ✕ that slips off it is no click: nothing closes, nothing is activated or moved, in the group of the active
/// record and in the other one. One held in place for long is a click, as on every button of the program (`make_app`): while
/// it is held nothing changes, let go it closes that record alone.
#[test]
fn a_held_or_slipped_press_on_a_cross_is_not_the_tabs() {
    for pressed in 1..=4 {
        for slip in [Vec2::ZERO, Vec2::new(8.0, 0.0), Vec2::new(-8.0, 0.0), Vec2::new(-60.0, 0.0), Vec2::new(0.0, 200.0)] {
            let mut w = grouped(&[2, 2], 1);
            w.ctx.options_mut(|o| o.input_options.max_click_duration = f64::INFINITY);
            let (mut want, p) = (tabs(&w), cross(&w, pressed));
            w.run(vec![egui::Event::PointerMoved(p)]);
            w.run(vec![event::primary(p, true)]);
            for k in 1..=4 {
                w.run(vec![egui::Event::PointerMoved(p + slip * (k as f32 / 4.0))]);
            }
            // (30 frames are 1.5 s.)
            w.idle(30);
            assert_eq!((tabs(&w), active(&w)), (want.clone(), Some(1)), "{pressed}, slipped {slip:?}: held");
            w.run(vec![event::primary(p + slip, false)]);
            w.idle(2);
            let mut stays = 1;
            if slip == Vec2::ZERO {
                want.retain(|t| t.0 != pressed);
                // (The active one closed: the tab after it.)
                stays = if pressed == 1 { 2 } else { 1 };
            }
            assert_eq!((tabs(&w), active(&w)), (want, Some(stays)), "{pressed}, slipped {slip:?}: let go");
        }
    }
}

/// A pick in the ▾ list of the other group makes the record active, the one in front there too.
#[test]
fn a_pick_in_the_other_groups_list_activates_it() {
    for picked in 1..=4 {
        let mut w = grouped(&[2, 2], 1);
        pick(&mut w, picked);
        assert_eq!(active(&w), Some(picked), "{picked} picked");
    }
}

/// With more tabs than fit a click or a small drag moves no tab, and the tabs shown stay where they are.
#[test]
fn a_small_drag_moves_no_tab_when_many_are_open() {
    let mut w = grouped(&[30], 20);
    let before = tabs(&w);
    let shown = |w: &Win| tabs(w).into_iter().map(|t| t.0).filter(|&s| tab(w, s).width() > 0.0).collect::<Vec<_>>();
    let row = shown(&w);
    assert!(row.len() > 5 && row.len() < 30, "{row:?}");
    for &s in &row {
        let p = tab(&w, s).center() - Vec2::new(20.0, 0.0);
        drag(&mut w, p, p + Vec2::new(8.0, 0.0), 4);
        assert_eq!((active(&w), tabs(&w)), (Some(s), before.clone()), "{s} dragged by 8");
        assert_eq!(shown(&w), row, "{s}: the same tabs shown");
    }
}

/// A tab dragged over several others goes to the place of the last one, in one move of the pointer as in many; the others keep
/// their order.
#[test]
fn a_tab_dragged_over_several_keeps_their_order() {
    for steps in [1, 3, 12] {
        for (from, to, want) in [(1, 4, [2, 3, 4, 1, 5]), (5, 2, [1, 5, 2, 3, 4])] {
            let mut w = grouped(&[5], 3);
            let (a, b) = (tab(&w, from), tab(&w, to));
            let past = b.width() / 4.0 * (b.center().x - a.center().x).signum();
            drag(&mut w, a.center() - Vec2::new(10.0, 0.0), b.center() + Vec2::new(past, 0.0), steps);
            assert_eq!(tabs(&w).iter().map(|t| t.0).collect::<Vec<_>>(), want, "{from} onto {to} in {steps}");
            assert_eq!(active(&w), Some(from));
        }
    }
}

/// The records as plain lists: in the order of the tabs with their groups, the active one, and which were active, the latest
/// last.
#[derive(Clone, Debug, PartialEq)]
struct Model {
    tabs: Vec<(u64, usize)>,
    active: u64,
    seen: Vec<u64>,
}

impl Model {
    fn group(&self, s: u64) -> usize {
        self.tabs.iter().find(|t| t.0 == s).expect("open").1
    }
    fn of(&self, g: usize) -> Vec<u64> {
        self.tabs.iter().filter(|t| t.1 == g).map(|t| t.0).collect()
    }
    fn groups(&self) -> usize {
        self.tabs.iter().map(|t| t.1).max().unwrap() + 1
    }
    fn front(&self, g: usize) -> Option<u64> {
        self.seen.iter().rev().copied().find(|&s| self.tabs.contains(&(s, g)))
    }
    fn activate(&mut self, s: u64) {
        self.active = s;
        self.seen.retain(|&x| x != s);
        self.seen.push(s);
    }
    /// The groups without a record go.
    fn prune(&mut self) {
        let used: Vec<usize> = (0..self.groups()).filter(|&g| !self.of(g).is_empty()).collect();
        self.tabs.iter_mut().for_each(|t| t.1 = used.iter().position(|&g| g == t.1).unwrap());
    }
    fn close(&mut self, s: u64) {
        let g = self.group(s);
        let place = self.of(g).iter().position(|&x| x == s).unwrap();
        self.tabs.retain(|t| t.0 != s);
        self.seen.retain(|&x| x != s);
        if self.active == s {
            let row = self.of(g);
            let beside = row.get(place).or(row.last()).copied();
            let to = beside.or_else(|| self.front(if g > 0 { g - 1 } else { 1 })).unwrap();
            self.activate(to);
        }
        self.prune();
    }
    /// The tab to the end of group `g`.
    fn move_to_group(&mut self, s: u64, g: usize) {
        self.tabs.retain(|t| t.0 != s);
        self.tabs.push((s, g));
        self.activate(s);
        self.prune();
    }
    /// The tab to the place of `onto` in its group, past those between.
    fn move_to_place(&mut self, s: u64, onto: u64) {
        let places: Vec<usize> = (0..self.tabs.len()).filter(|&i| self.tabs[i].1 == self.group(s)).collect();
        let mut row: Vec<(u64, usize)> = places.iter().map(|&i| self.tabs[i]).collect();
        let (a, b) = (row.iter().position(|t| t.0 == s).unwrap(), row.iter().position(|t| t.0 == onto).unwrap());
        let t = row.remove(a);
        row.insert(b, t);
        places.into_iter().zip(row).for_each(|(i, t)| self.tabs[i] = t);
        self.activate(s);
    }
}

/// A random run of opens, closes by the mouse and by the key, picks in the lists, clicks, drags within and between the groups
/// and Ctrl+Tab agrees with the plain lists.
#[test]
fn a_random_run_of_the_tabs_agrees_with_plain_lists() {
    for seed in 1u64..=4 {
        let mut w = grouped(&[3, 2], 1);
        let mut m = Model { tabs: tabs(&w), active: 1, seen: (2..=5).chain([1]).collect() };
        // (The groups' front records before the first step.)
        for s in [4, 2, 1] {
            activate(&mut w, s);
            m.activate(s);
        }
        let mut x = seed;
        let mut log = Vec::new();
        for _ in 0..70 {
            let mut rnd = |n: usize| {
                x = x.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
                ((x >> 33) as usize) % n
            };
            let s = m.tabs[rnd(m.tabs.len())].0;
            let (g, op, other) = (m.group(s), rnd(9), rnd(8));
            let shown = tab(&w, s).width() > 0.0;
            let crossed = w.app.geo.tab_crosses.iter().any(|c| c.0 == s);
            let what = match op {
                0 | 1 if m.tabs.len() < 8 => {
                    w.app.dispatch(Command::Demo);
                    let d = w.app.docs.last_mut().unwrap();
                    d.path = Some(name(d.serial).into());
                    let new = d.serial;
                    w.idle(2);
                    let g = m.group(m.active);
                    m.tabs.push((new, g));
                    m.activate(new);
                    format!("open {new}")
                }
                2 if m.tabs.len() > 2 && crossed => {
                    let p = cross(&w, s);
                    w.press(Primary, p, p);
                    m.close(s);
                    format!("✕ of {s}")
                }
                3 if m.tabs.len() > 2 && m.front(g) == Some(s) => {
                    cross_by_key(&mut w, s);
                    m.close(s);
                    format!("✕ of {s} by the key")
                }
                4 => {
                    pick(&mut w, s);
                    m.activate(s);
                    format!("{s} in the list")
                }
                5 if shown => {
                    let row: Vec<u64> = m.of(g).into_iter().filter(|&o| o != s && tab(&w, o).width() > 0.0).collect();
                    let Some(&onto) = row.get(other % row.len().max(1)) else { continue };
                    let (a, b) = (tab(&w, s), tab(&w, onto));
                    let past = b.width() / 4.0 * (b.center().x - a.center().x).signum();
                    drag(&mut w, a.center() - Vec2::new(10.0, 0.0), b.center() + Vec2::new(past, 0.0), 1 + other);
                    m.move_to_place(s, onto);
                    format!("{s} dragged onto {onto}")
                }
                6 if shown => {
                    // Over a group's view: into it, or its own group's: a new one after it.
                    let to = other % m.groups();
                    if to == g && (m.of(g).len() < 2 || m.groups() > 2) {
                        continue;
                    }
                    let (from, view) = (tab(&w, s).center() - Vec2::new(10.0, 0.0), w.app.geo.mdi_wins[to].center());
                    drag(&mut w, from, view, 6);
                    if to == g {
                        m.tabs.iter_mut().filter(|t| t.1 > g).for_each(|t| t.1 += 1);
                        m.move_to_group(s, g + 1);
                    } else {
                        m.move_to_group(s, to);
                    }
                    format!("{s} dragged to group {to}")
                }
                7 if shown => {
                    let p = tab(&w, s).center() - Vec2::new(10.0, 0.0);
                    w.press(Primary, p, p);
                    m.activate(s);
                    format!("{s} clicked")
                }
                8 => {
                    let back = other % 2 == 1;
                    w.run(vec![event::key_mod(egui::Key::Tab, egui::Modifiers { shift: back, ..egui::Modifiers::CTRL })]);
                    w.idle(2);
                    let order: Vec<u64> = (0..m.groups()).flat_map(|g| m.of(g)).collect();
                    let (i, n) = (order.iter().position(|&o| o == m.active).unwrap(), order.len());
                    m.activate(order[(i + if back { n - 1 } else { 1 }) % n]);
                    format!("Ctrl+Tab, back {back}")
                }
                _ => continue,
            };
            log.push(what);
            assert_eq!((tabs(&w), active(&w)), (m.tabs.clone(), Some(m.active)), "seed {seed}: {log:#?}");
            for g in 0..m.groups() {
                assert_eq!(w.app.group_front(g).map(|i| w.app.docs[i].serial), m.front(g), "seed {seed}, the front of {g}: {log:#?}");
            }
        }
        assert!(log.len() > 30, "{}", log.len());
    }
}
