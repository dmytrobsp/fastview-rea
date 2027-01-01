//! The diagram windows driven in tests: a window's content alone, in an outside window's pass or docked where the
//! application has it, and what a user does there.

use super::*;
use crate::popmenu::area_id;
use crate::testkit::{event, Frame, Harness};
use eframe::egui::{Event, PointerButton};

/// One diagram's window alone.
pub struct Alone {
    pub pane: PaneId,
    pub outside: bool,
}

impl Frame for Alone {
    fn ui(&mut self, app: &mut App, ctx: &egui::Context) {
        app.geo.pane_canvas.clear();
        app.geo.pane_grid.clear();
        app.outside.drawing = self.outside.then_some(self.pane);
        egui::CentralPanel::default().frame(egui::Frame::none()).show(ctx, |ui| match self.pane.kind {
            crate::app::Pane::Frequency => app.frequency_pane(ui, self.pane),
            crate::app::Pane::Vector => app.vector_pane(ui, self.pane),
            _ => app.plane_pane(ui, self.pane),
        });
        app.diagram_popup(ctx);
        app.outside.drawing = None;
    }
}

pub type Rig = Harness<Alone>;

/// The content of a window of its own and of a pane docked at the right, at 100 %.
pub const OWN: Vec2 = Vec2 { x: 1080.0, y: 680.0 };
pub const PANE: Vec2 = Vec2 { x: 360.0, y: 690.0 };

/// Diagram `pane` of `app`, `size` large: in a window of its own (`outside`), or docked where `app` has it.
pub fn rig(app: App, pane: PaneId, size: Vec2, outside: bool) -> Rig {
    let mut r = Harness::of(app, size, Alone { pane, outside });
    r.ctx.set_fonts(crate::app_fonts());
    r.idle(3);
    r
}

/// The whole main window.
pub struct Whole;

impl Frame for Whole {
    fn ui(&mut self, app: &mut App, ctx: &egui::Context) {
        app.frame_ui(ctx);
    }
}

impl Rig {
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
        let bar = self.app.insts[self.own.pane].toolbar.expect("the toolbar drawn");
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

    /// The tooltip of the button whose title starts with `title`: its texts in one line.
    pub fn tip(&mut self, title: &str) -> String {
        self.button(title);
        let tip = self.ctx.memory(|m| m.area_rect(egui::Id::new("fv_rtip_area"))).expect("a tooltip");
        self.texts().into_iter().filter(|(_, r)| tip.contains_rect(*r)).map(|t| t.0).skip_while(|t| !t.starts_with(title)).collect::<Vec<_>>().join(" ")
    }

    /// The visors whose colours the toolbar has.
    fn bar_visors(&mut self) -> Vec<usize> {
        self.idle(1);
        let bar = self.app.insts[self.own.pane].toolbar.expect("the toolbar drawn");
        let has = |k: usize| self.shapes.iter().any(|c| matches!(&c.shape, egui::Shape::LineSegment { points, stroke } if stroke.color == egui::epaint::ColorMode::Solid(crate::theme::VISOR[k]) && bar.contains(points[0])));
        (0..3).filter(|k| has(*k)).collect()
    }

    /// The visor button names what the diagram reads: the chosen visor (`plane`: pair) while the record shows it, else the
    /// record's own, with the reason in the tooltip; the list keeps its mark on the choice, which comes back with the visor.
    pub fn visor_button_names_what_is_read(mut self) {
        let _g = crate::i18n::isolate();
        let p = self.own.pane;
        let plane = !matches!(p.kind, Pane::Vector | Pane::Frequency);
        let (name, chosen, own, read) = if plane { ("Візири", "В2 / В3", VisorChoice::Pair(1, 2), "В1 / В2") } else { ("Візир", "В3", VisorChoice::One(2), "В1") };
        let (own_colours, read_colours) = if plane { (vec![1, 2], vec![0, 1]) } else { (vec![2], vec![0]) };
        self.app.docs[0].v_shown = [true; 3];
        self.app.diag_cmd(p, DiagCmd::Visor(own));
        // Shown; В3 hidden; shown again; В2 hidden too; a record that shows none becomes the active one.
        for (shown, hidden) in [([true; 3], ""), ([true, true, false], "В3"), ([true; 3], ""), ([true, false, false], if plane { "В2, В3" } else { "В3" }), ([true; 3], "another")] {
            self.app.docs[0].v_shown = shown;
            if hidden == "another" {
                self.app.dispatch(crate::app::Command::Demo);
                assert!(self.app.active == Some(1) && !self.app.docs[1].v_shown[2]);
            }
            let what = format!("{p:?}, outside {}, hidden {hidden:?}", self.own.outside);
            let now = if hidden.is_empty() { chosen } else { read };
            let tip = self.tip(name);
            assert!(tip.starts_with(&format!("{name}: {now} ")), "{what}: {tip}");
            assert_eq!(tip.contains("приховано"), !hidden.is_empty(), "{what}: {tip}");
            if !hidden.is_empty() {
                let hidden = if hidden != "another" { hidden } else if plane { "В2, В3" } else { "В3" };
                assert!(tip.ends_with(&format!("приховано: {hidden}; діаграма читає {read}")), "{what}: {tip}");
            }
            assert_eq!(self.bar_visors(), if now == chosen { own_colours.clone() } else { read_colours.clone() }, "{what}");
            if self.own.outside {
                let bar = self.app.insts[p].toolbar.unwrap();
                assert!(self.texts().iter().any(|(t, r)| bar.contains(r.center()) && *t == format!("{name}: {now}")), "{what}: the label");
            }
            let marked: Vec<String> = self.app.visor_list(p).rows.into_iter().filter(|r| r.mark == droplist::Mark::Radio(true)).map(|r| r.text).collect();
            assert_eq!(marked, [chosen], "{what}: the choice keeps its mark");
        }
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
        self.app.open_list(self.own.pane)
    }

    /// The row of the open list with that text (the list is painted over the rest).
    pub fn row(&mut self, text: &str) -> Pos2 {
        let list = self.ctx.memory(|m| m.area_rect(area_id("fv_diag_menu", self.app.diag.serial))).expect("a list open");
        self.texts().iter().rev().find(|(t, r)| t == text && list.contains(r.center())).unwrap_or_else(|| panic!("no row «{text}»")).1.center()
    }
}
