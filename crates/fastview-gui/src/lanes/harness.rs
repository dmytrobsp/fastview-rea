//! What the lane view's tests share: the view driven headless, and the helpers that more than one file of them uses.

use super::*;
use crate::testkit::{self, demo_app, event};

pub(super) const SCREEN: Vec2 = Vec2::new(1200.0, 1500.0);

/// The oscillogram view of the active record, filling the window but for the panel's margin.
#[derive(Default)]
pub(super) struct Lanes {
    /// A window drawn over the lanes (its area id, order, rect).
    pub(super) cover: Option<(egui::Id, egui::Order, Rect)>,
}

impl testkit::Frame for Lanes {
    fn ui(&mut self, app: &mut App, ctx: &egui::Context) {
        egui::CentralPanel::default().show(ctx, |ui| app.lanes_ui(ui));
        app.finish_drag_cursor(ctx);
        if let Some((id, order, r)) = self.cover {
            egui::Area::new(id).order(order).fixed_pos(r.min).show(ctx, |ui| {
                ui.allocate_exact_size(r.size(), egui::Sense::click_and_drag());
            });
        }
    }
}

pub(super) type Harness = testkit::Harness<Lanes>;

impl Harness {
    pub(super) fn new() -> Harness {
        let mut h = Harness::of(demo_app(), SCREEN, Lanes::default());
        h.idle(2);
        h
    }

    pub(super) fn button(&mut self, pos: Pos2, button: egui::PointerButton) {
        self.click_at_once(pos, button);
        self.idle(2);
    }

    pub(super) fn menu_rect(&self) -> Rect {
        let m = self.app.lane_menu.expect("a menu is open");
        self.ctx.memory(|mem| mem.area_rect(egui::Id::new("fv_lane_menu").with(m.serial))).expect("menu area")
    }

    /// Centre of stats-panel row `li`, from the layout `lanes_ui` uses
    /// (central panel margin 8 px, no scroll).
    pub(super) fn row(&self, li: usize) -> Pos2 {
        let rows = lane_layout(self.app.active_doc().unwrap());
        let top: f32 = 8.0 + rows[..li].iter().map(|r| r.h).sum::<f32>();
        Pos2::new(40.0, top + rows[li].h / 2.0)
    }

    /// Bottom of the plot (top of the ruler / difference band).
    pub(super) fn plot_bottom(&self) -> f32 {
        let band = g::ruler_h() + if self.app.active_doc().unwrap().diff_band { g::diff_band_h() } else { 0.0 };
        SCREEN.y - 8.0 - HSCROLL_H - band
    }

    /// Rows whose centre is above the bottom band.
    pub(super) fn rows(&self) -> usize {
        let n = lane_layout(self.app.active_doc().unwrap()).len();
        (0..n).take_while(|&li| self.row(li).y < self.plot_bottom()).count()
    }

    pub(super) fn doc(&self) -> &crate::app::Doc {
        self.app.active_doc().unwrap()
    }
}

/// The text shapes of the last frame: (text, colour, position).
pub(super) fn texts(h: &Harness) -> Vec<(String, Color32, Pos2)> {
    h.shapes
        .iter()
        .filter_map(|c| match &c.shape {
            Shape::Text(t) => Some((t.galley.text().to_string(), t.galley.job.sections.first().map(|s| s.format.color)?, t.pos)),
            _ => None,
        })
        .collect()
}

/// Press, move, release with the left button.
pub(super) fn drag(h: &mut Harness, from: Pos2, to: Pos2) {
    let ev = |pos, pressed| event::primary(pos, pressed);
    h.frame(vec![egui::Event::PointerMoved(from), ev(from, true)]);
    for t in [0.25f32, 0.5, 0.75, 1.0] {
        h.frame(vec![egui::Event::PointerMoved(from + (to - from) * t)]);
    }
    h.frame(vec![ev(to, false)]);
    h.frame(vec![]);
}

pub(super) fn name_pos(h: &Harness, li: usize) -> Pos2 {
    let top: f32 = 8.0 + lane_layout(h.doc())[..li].iter().map(|r| r.h).sum::<f32>();
    Pos2::new(30.0, top + crate::laneheader::metrics().top + crate::laneheader::metrics().row / 2.0)
}

pub(super) fn open_rename(h: &mut Harness, li: usize) {
    let at = name_pos(h, li);
    h.button(at, egui::PointerButton::Primary);
    h.button(at, egui::PointerButton::Primary);
}

/// One key pressed, then frames to draw it (a window newly shown is drawn from its second frame).
pub(super) fn key(h: &mut Harness, key: egui::Key) {
    h.frame(vec![event::key(key)]);
    h.frame(vec![]);
    h.frame(vec![]);
}

/// Where the keys are in the open menu.
pub(super) fn keys(h: &Harness) -> crate::widgets::panel::keys::Keys {
    let id = lane_menu_id(h.app.lane_menu.expect("a menu is open").serial);
    h.ctx.data(|d| d.get_temp::<crate::widgets::panel::Open>(id)).expect("the menu's keys").keys
}

/// The middles of the ticks and dots of the open menu's checked rows that have no image.
pub(super) fn marks(h: &Harness) -> Vec<Pos2> {
    crate::widgets::panel::marks(&h.ctx, lane_menu_id(h.app.lane_menu.expect("a menu is open").serial), &h.shapes)
}

/// The analog channel the open menu is about.
pub(super) fn selected(h: &Harness) -> usize {
    match h.doc().selected_analog()[..] {
        [i] => i,
        _ => panic!("one channel selected"),
    }
}

/// A synthetic lane: non-round values, a stretch of NaN and one infinity.
pub(super) fn lane_value(k: usize) -> f64 {
    match k {
        700..=719 => f64::NAN,
        1500 => f64::INFINITY,
        900 | 1901 => f64::NAN,
        k if k % 97 == 13 => 4.4,
        k if k % 131 == 7 => -4.3,
        _ => (k as f64 * 0.0731).sin() * 3.17 + (k as f64 * 0.0049).cos() * 1.3,
    }
}

pub(super) fn series(p: &egui::Painter, step: f64, through_nonfinite: bool, f: f64) {
    let x_of = move |k: f64| (k * step) as f32;
    draw_series(p, (0, 2399), &lane_value, &x_of, 10.0, 100.0, (-4.5, 4.5), Color32::from_rgb(200, 30, 60), f, through_nonfinite, (Gaps::NONE, 2400));
}

// ---- the grips (`lanesize`): lane height, panel width, lane order ----

/// The y of lane `li`'s bottom border in the harness's view (margin 8).
pub(super) fn border_y(h: &Harness, li: usize) -> f32 {
    8.0 + lane_layout(h.doc())[..=li].iter().map(|r| r.h).sum::<f32>()
}

pub(super) fn heights(h: &Harness) -> Vec<f32> {
    lane_layout(h.doc()).iter().map(|r| r.h).collect()
}

/// Presses at `from` and moves (a few frames) to `to`, the button still down.
pub(super) fn hold(h: &mut Harness, from: Pos2, to: Pos2) {
    h.frame(vec![egui::Event::PointerMoved(from), event::primary(from, true)]);
    for t in [0.5f32, 1.0] {
        h.frame(vec![egui::Event::PointerMoved(from + (to - from) * t)]);
    }
    h.frame(vec![]);
}

pub(super) fn release(h: &mut Harness, at: Pos2) {
    h.frame(vec![event::primary(at, false)]);
    h.frame(vec![]);
}

/// Press on stats row `from` (selecting its lane), move to `to` and release there.
pub(super) fn drag_row_to(h: &mut Harness, from: usize, to: Pos2) {
    let a = h.row(from);
    h.frame(vec![egui::Event::PointerMoved(a), event::primary(a, true)]);
    let steps = ((to - a).length() / 5.0).ceil().max(1.0) as usize;
    for k in 1..=steps {
        h.frame(vec![egui::Event::PointerMoved(a + (to - a) * (k as f32 / steps as f32))]);
    }
    h.frame(vec![]);
}

pub(super) fn analog_keys(h: &Harness) -> Vec<ChanKey> {
    lane_layout(h.doc()).iter().map(|r| r.key).filter(|k| !matches!(k, Lane::Digital(_))).collect()
}

/// The demo with three discrete channels and an added time axis below the first lane.
pub(super) fn with_axis() -> (Harness, ChanKey) {
    crate::dpi::set(96);
    let mut h = Harness::new();
    let d = h.app.active_doc_mut().unwrap();
    while d.osc.digital.len() < 3 {
        let mut c = d.osc.digital[0].clone();
        c.id = format!("D{}", d.osc.digital.len() + 1);
        d.osc.digital.push(c);
        d.digital_visible.push(true);
    }
    d.selection = [ChanKey::Analog(0)].into();
    let id = d.add_axis("Axis", TimeUnit::Milli, crate::timeaxis::AxisZero::Start, true);
    d.selection.clear();
    h.idle(2);
    (h, ChanKey::Axis(id))
}

// ---- round 4: the kept grip expires; the yields in their own columns ----

/// Two lanes selected with factors 1.3 and 0.9 (as the double-click tests have them).
pub(super) fn two_selected(h: &mut Harness) {
    let d = h.app.active_doc_mut().unwrap();
    d.chans[0].height = Some(1.3);
    d.chans[1].height = Some(0.9);
    d.selection = [Lane::Analog(0), Lane::Analog(1)].into_iter().collect();
}

pub(super) fn idle(h: &mut Harness, secs: f64) {
    for _ in 0..(secs / 0.05).ceil() as usize {
        h.frame(vec![]);
    }
}
