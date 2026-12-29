//! The test kit of the diagram windows: one window's content driven alone, its texts, buttons and lists found by what they
//! say.

use super::ListId;
use crate::app::{App, Pane, PaneId};
use crate::popmenu::area_id;
use crate::testkit::{event, Frame, Harness};
use eframe::egui::{self, pos2, Event, PointerButton, Pos2, Rect, Vec2};

/// The content of diagram `p`'s window.
pub struct Alone {
    pub p: PaneId,
    /// In an outside window's pass, else docked where the application has it.
    pub outside: bool,
}

impl Frame for Alone {
    fn ui(&mut self, app: &mut App, ctx: &egui::Context) {
        app.geo.pane_canvas.clear();
        app.geo.pane_grid.clear();
        app.outside.drawing = self.outside.then_some(self.p);
        egui::CentralPanel::default().frame(egui::Frame::none()).show(ctx, |ui| match self.p.kind {
            Pane::Vector => app.vector_pane(ui, self.p),
            _ => app.plane_pane(ui, self.p),
        });
        app.diagram_popup(ctx);
        app.outside.drawing = None;
    }
}

pub type Rig = Harness<Alone>;

impl Rig {
    /// The window of diagram `p` alone, `size` large: in an outside window's pass, or docked where `app` has it.
    pub fn new(app: App, p: PaneId, size: Vec2, outside: bool) -> Rig {
        let mut r = Harness::of(app, size, Alone { p, outside });
        r.ctx.set_fonts(crate::app_fonts());
        r.idle(3);
        r
    }

    /// The texts painted, each with its rectangle.
    pub fn texts(&mut self) -> Vec<(String, Rect)> {
        self.idle(1);
        self.shapes
            .iter()
            .filter_map(|c| match &c.shape {
                egui::Shape::Text(t) => {
                    let r = Rect::from_min_size(t.pos, t.galley.size());
                    c.clip_rect.intersects(r).then(|| (t.galley.text().to_string(), r))
                }
                _ => None,
            })
            .collect()
    }

    pub fn has(&mut self, t: &str) -> bool {
        self.texts().iter().any(|(s, _)| s == t)
    }

    /// The place of the button whose tooltip is titled `title`, found by resting on every place along the toolbar.
    pub fn button(&mut self, title: &str) -> Pos2 {
        let bar = self.app.insts[self.own.p].toolbar.expect("the toolbar drawn");
        let mut y = bar.top() + 20.0;
        while y < bar.bottom() {
            let mut x = bar.left() + 14.0;
            while x < bar.right() {
                let at = pos2(x, y);
                self.frame(vec![Event::PointerMoved(at)]);
                self.t += 1.0;
                self.idle(2);
                if self.texts().iter().any(|(t, r)| r.top() > bar.bottom() - 6.0 && t.starts_with(title) && r.left() < x + 60.0) && self.tip_is(title) {
                    return at;
                }
                x += 24.0;
            }
            y += 34.0;
        }
        panic!("no button «{title}»");
    }

    /// The tooltip's own layer has a text that starts with `title`.
    fn tip_is(&self, title: &str) -> bool {
        let Some(tip) = self.ctx.memory(|m| m.area_rect(egui::Id::new("fv_rtip_area"))) else { return false };
        self.shapes.iter().any(|c| matches!(&c.shape, egui::Shape::Text(t) if tip.contains(t.pos) && t.galley.text().starts_with(title)))
    }

    pub fn click(&mut self, at: Pos2) {
        self.arrive_and_click(at, PointerButton::Primary, Default::default());
        self.idle(2);
    }

    /// The press and the release in one pass.
    pub fn click_one_pass(&mut self, at: Pos2) {
        self.frame(vec![Event::PointerMoved(at)]);
        self.frame(vec![event::primary(at, true), event::primary(at, false)]);
        self.idle(2);
    }

    pub fn open(&self) -> Option<ListId> {
        self.app.open_list(self.own.p)
    }

    /// The row of the open list with that text.
    pub fn row(&mut self, text: &str) -> Pos2 {
        let list = self.ctx.memory(|m| m.area_rect(area_id("fv_diag_menu", self.app.diag.serial))).expect("a list open");
        // The last one painted: the same text may lie under the list.
        self.texts().iter().rev().find(|(t, r)| t == text && list.contains(r.center())).unwrap_or_else(|| panic!("no row «{text}»")).1.center()
    }
}
