//! The diagram windows in one style (design `2026-12-29-diagram-windows`): a toolbar on top, the diagram, its tables
//! beside or below it, the drop-down lists. What the four windows share is here and in the files beside, free of any
//! one diagram:
//!
//! - this file: which arrangement a window has ([`arrange`]), where its parts lie ([`areas`]), its sizes ([`Look`]) and
//!   the sample of a channel's line ([`Sample`]);
//! - `toolbar`: the row of buttons, toggles and fields; wraps, never cuts;
//! - `droplist`: the list a button drops: fixed commands, then rows that scroll;
//! - `table`: tables of whole rows under a header, sharing a height;
//! - `namelist`: the framed list of names of a diagram without values, and the room it leaves the diagram;
//! - `names`: where the channels' names stand so that they do not cover each other;
//! - `icons`: the toolbar's pictures;
//! - `chars`: the characteristics' panel of the circle and the differential diagram.
//!
//! A diagram floating inside the main window (where outside windows are not made: Linux, macOS) opens at its create size,
//! 500 × 500, not at the 1080 × 720 of an outside one ([`first_window`]), which would cover the main window: so it has
//! the docked arrangement until it is made wider.
//!
//! One file per diagram stands on them: `vector`, `frequency`, `plane` (the circle and the differential diagram). A window is built so: `App::diag_host` says where the pane is,
//! [`arrange`] and the toolbar's height give the [`areas`]; the toolbar's click is an [`Act`], run by `App::bar_act`; a
//! list is named by a [`ListId`], and its rows are made in `App::diag_list` each time it is drawn, so a tick shows at
//! once. The open list is `DiagState::menu`, so what closes a
//! menu closes it too. After drawing, `App::diag_frame` tells the rest of the program where the parts are: the channel
//! drops, the copy focus and the copied picture's size ([`crate::diaginst::DiagramInst::content`]).

pub(crate) mod chars;
pub(crate) mod droplist;
pub(crate) mod icons;
pub(crate) mod namelist;
pub(crate) mod names;
#[cfg(test)]
mod gap_tests;
#[cfg(test)]
mod rig;
pub(crate) mod table;
pub(crate) mod toolbar;
pub(crate) mod frequency;
pub(crate) mod plane;
mod vector;

use crate::app::{App, CopyFocus, Pane, PaneId};
use crate::diaginst::VisorChoice;
use crate::diagram::DiagCmd;
use crate::docking::{Edge, Place};
use crate::dpi::{font, s};
use crate::i18n::{tr, tr_args};
use eframe::egui::{self, pos2, vec2, Color32, Pos2, Rect, Stroke, Vec2};

/// Where a diagram's window is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Host {
    /// A window of its own, outside the main one or floating in it: arranged by its width.
    Free,
    /// Docked at (or slid out of) that edge of the main window.
    Docked(Edge),
}

/// How the parts of a diagram's window lie.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Arrangement {
    /// A toolbar with labels, the side panel at the right.
    Window,
    /// Icons only, the tables below the diagram.
    Below,
    /// Icons only, the tables beside the diagram: a pane docked at the top or the bottom, wide and low.
    Beside,
}

/// A free window narrower than this has the docked arrangement (points at 100 %).
const NARROW: f32 = 640.0;
/// A pane at the top or the bottom narrower than this has its tables below as well.
const BESIDE_LEAST: f32 = 480.0;
/// The side panel's width in a window.
const PANEL_W: f32 = 340.0;
/// A table's width beside a low docked diagram.
const COLUMN_W: f32 = 320.0;
/// The least the diagram keeps of a docked pane's height, and of its width beside the tables.
const DIAGRAM_LEAST: f32 = 120.0;
const DIAGRAM_LEAST_W: f32 = 200.0;

/// The arrangement of a window at `host`, `width` points wide on this display.
pub(crate) fn arrange(host: Host, width: f32) -> Arrangement {
    match host {
        Host::Free if width >= s(NARROW) => Arrangement::Window,
        Host::Docked(Edge::Top | Edge::Bottom) if width >= s(BESIDE_LEAST) => Arrangement::Beside,
        _ => Arrangement::Below,
    }
}

/// The parts of a window under its toolbar.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Areas {
    pub diagram: Rect,
    /// Where the tables go (their margins inside); none when they have no room or there are none.
    pub panel: Option<Rect>,
    /// The tables' places in it.
    pub tables: table::Placed,
}

/// Lays `content` (what the toolbar left) out for tables of `rows` rows each.
pub(crate) fn areas(arr: Arrangement, content: Rect, rows: &[usize]) -> Areas {
    areas_least(arr, content, rows, s(DIAGRAM_LEAST))
}

/// [`areas`] where the diagram keeps `least` of the height over its tables.
pub(crate) fn areas_least(arr: Arrangement, content: Rect, rows: &[usize], least: f32) -> Areas {
    let look = Look::of(arr);
    let some = rows.iter().filter(|&&r| r > 0).count();
    match arr {
        // The panel stands also without a table: the diagram keeps its place as channels come and go.
        Arrangement::Window => {
            let x = (content.right() - s(PANEL_W)).max(content.left()).round();
            let panel = content.with_min_x(x);
            Areas { diagram: content.with_max_x(x), panel: Some(panel), tables: table::stack(rows, panel, &look, None) }
        }
        // Beside the diagram the tables take none of its height: they stay as long as they have room for a row.
        Arrangement::Beside => {
            let each = ((content.width() - s(DIAGRAM_LEAST_W)) / some.max(1) as f32).min(s(COLUMN_W)).floor();
            // Too little for a column a table: under each other in one.
            let one = some > 1 && each < s(COLUMN_W) * 0.75;
            let w = if one { s(COLUMN_W).min(content.width() - s(DIAGRAM_LEAST_W)) } else { each * some as f32 };
            let panel = content.with_min_x((content.right() - w).round());
            let tables = if one { table::stack(rows, panel, &look, Some(table::DOCKED_ROWS)) } else { table::columns(rows, panel, &look, Some(table::DOCKED_ROWS)) };
            if tables.slots.is_empty() {
                return Areas { diagram: content, panel: None, tables };
            }
            Areas { diagram: content.with_max_x(panel.left()), panel: Some(panel), tables }
        }
        Arrangement::Below => {
            let room = content.with_min_y((content.top() + least).min(content.bottom()));
            let tables = table::stack(rows, room, &look, Some(table::DOCKED_ROWS));
            if tables.slots.is_empty() {
                return Areas { diagram: content, panel: None, tables };
            }
            // The tables at the foot, the rest is the diagram's.
            let down = (content.bottom() - tables.bottom).floor();
            let tables = tables.moved(vec2(0.0, down));
            let y = room.top() + down;
            Areas { diagram: content.with_max_y(y), panel: Some(content.with_min_y(y)), tables }
        }
    }
}

/// The sizes of an arrangement, at the display scale.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Look {
    /// Buttons with labels, the larger sizes: the window's.
    pub wide: bool,
    /// The tables' text and row, their side margins, and the room over the first header, between two tables and under
    /// the last row.
    pub text: f32,
    pub row: f32,
    pub side: f32,
    pub top: f32,
    pub between: f32,
    pub foot: f32,
    /// The names at the diagram, the labels round it and the values in it.
    pub name: f32,
    pub label: f32,
    pub scale: f32,
}

impl Look {
    pub fn of(arr: Arrangement) -> Look {
        if arr == Arrangement::Window {
            Look { wide: true, text: font(13.5), row: s(30.0), side: s(18.0), top: s(12.0), between: s(24.0), foot: s(12.0), name: font(13.0), label: font(11.0), scale: font(10.0) }
        } else {
            Look { wide: false, text: font(12.5), row: s(26.0), side: s(12.0), top: s(4.0), between: s(10.0), foot: s(13.0), name: font(11.0), label: font(10.0), scale: font(9.0) }
        }
    }
}

/// The sample of a channel's line in a table or a list.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Sample {
    None,
    /// An arrow, dashed for a current: the vector diagram's.
    Arrow { color: Color32, dashed: bool },
    /// A plain line: the planes' and the frequency diagram's.
    Line(Color32),
    /// Visors: a short bar each.
    Visors([Option<Color32>; 2]),
}

impl Sample {
    /// The room it takes before its text.
    pub fn width(&self) -> f32 {
        match self {
            Sample::None => 0.0,
            Sample::Arrow { .. } | Sample::Line(_) => s(22.0),
            Sample::Visors([_, Some(_)]) => s(12.0),
            Sample::Visors(_) => s(6.0),
        }
    }

    /// Paints it from `at`, the middle of its left edge.
    pub fn paint(&self, p: &egui::Painter, at: Pos2) {
        let at = pos2(at.x.round(), at.y.round());
        let pen = |c| Stroke::new(crate::dpi::line(2.0), c);
        match *self {
            Sample::None => {}
            Sample::Arrow { color, dashed } => {
                let (x1, tip) = (at.x + s(15.0), at.x + self.width());
                let line = [at, pos2(x1, at.y)];
                if dashed {
                    p.extend(egui::Shape::dashed_line(&line, pen(color), s(5.0), s(2.5)));
                } else {
                    p.line_segment(line, pen(color));
                }
                p.add(egui::Shape::convex_polygon(vec![pos2(tip, at.y), pos2(tip - s(8.0), at.y - s(3.5)), pos2(tip - s(8.0), at.y + s(3.5))], color, Stroke::NONE));
            }
            Sample::Line(color) => {
                p.line_segment([at, pos2(at.x + self.width(), at.y)], pen(color));
            }
            Sample::Visors(v) => {
                for (k, c) in v.into_iter().flatten().enumerate() {
                    let x = at.x + s(4.0) + k as f32 * s(6.0);
                    p.line_segment([pos2(x, at.y - s(6.0)), pos2(x, at.y + s(6.0))], pen(c));
                }
            }
        }
    }
}

/// A drop-down list of a diagram's toolbar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ListId {
    Channels,
    /// The vector diagram's angle reference.
    Angle,
    Visor,
    /// What the values are: the circle diagram's, the frequency diagram's.
    Values,
}

/// What a toolbar's button does.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Act {
    /// Drops that list, or closes it.
    List(ListId),
    Cmd(DiagCmd),
    /// Shows or hides the characteristics beside a docked plane.
    Characteristics,
}

/// Vertical visor `k`'s name: «В1».
pub(crate) fn visor_name(k: u8) -> String {
    tr(["visor-v1", "visor-v2", "visor-v3"][usize::from(k.min(2))])
}

/// The «Візир» / «Візири» button of a diagram's toolbar ([`App::visor_button`]).
pub(crate) struct VisorButton {
    label: String,
    /// The visor read, on a plane both: the picture's colours.
    pub read: (u8, u8),
    tip: String,
}

impl VisorButton {
    pub fn item<'a>(self, icon: icons::Icon<'a>, name: &str, enabled: bool) -> toolbar::Item<'a, Act> {
        toolbar::Item::Button(toolbar::Button { icon, name: tr(name), choice: Some(toolbar::Choice::Words(self.label)), tip: self.tip, kind: toolbar::Kind::Drop, enabled, act: Act::List(ListId::Visor) })
    }
}

/// The window of a diagram pulled out of the main one for the first time: its outer corner at `corner` and its client
/// 1080 × 720 at 100 %, inside the work area `work` (none known: as it is). `frame` is what the window's own frame takes
/// at its left and top.
pub(crate) fn first_window(corner: Pos2, work: Option<Rect>, frame: Vec2) -> Rect {
    let want = vec2(s(1080.0), s(720.0));
    let Some(w) = work else { return Rect::from_min_size(corner, want) };
    // The frame's right and bottom borders are as wide as the left one.
    let around = vec2(2.0 * frame.x, frame.y + frame.x);
    let size = want.min((w.size() - around).max(Vec2::ZERO));
    let most = w.max - size - around;
    Rect::from_min_size(pos2(corner.x.min(most.x).max(w.left()), corner.y.min(most.y).max(w.top())), size)
}

impl App {
    /// Where the window of diagram `p` is, for its arrangement.
    pub(crate) fn diag_host(&self, p: PaneId) -> Host {
        let docks = &self.dock.docks;
        let unit = docks.host(p);
        if self.outside.drawing.is_some() || docks[unit].place.floats() || !matches!(docks[unit].place, Place::Docked | Place::AutoHide) {
            Host::Free
        } else {
            Host::Docked(docks.edge(unit))
        }
    }

    /// The visor button of diagram `p` names what the diagram reads. A chosen visor that the record hides (one of a pair
    /// too) is not read ([`VisorChoice::read`]): the tooltip, `tip` else, says so, and the list keeps its mark on it.
    pub(crate) fn visor_button(&self, p: PaneId, tip: &str) -> VisorButton {
        let (chosen, d) = (self.insts[p].visor, self.active_doc());
        let read = match chosen {
            VisorChoice::One(k) if d.is_some_and(|d| chosen.read(d) == chosen) => (k.min(2), 1),
            _ => chosen.pair(d),
        };
        let one = !matches!(p.kind, Pane::Circle | Pane::Differential);
        let named = |v: VisorChoice| match v {
            VisorChoice::Follow => tr("dw-visor-record"),
            VisorChoice::One(k) => visor_name(k),
            VisorChoice::Pair(a, b) => format!("{} / {}", visor_name(a), visor_name(b)),
        };
        let Some(d) = d.filter(|d| chosen.read(d) != chosen) else { return VisorButton { label: named(chosen), read, tip: tr(tip) } };
        let label = named(if one { VisorChoice::One(read.0) } else { VisorChoice::Pair(read.0, read.1) });
        let of = match chosen {
            VisorChoice::Follow => Vec::new(),
            VisorChoice::One(k) => vec![k],
            VisorChoice::Pair(a, b) => vec![a, b],
        };
        let hidden: Vec<String> = of.into_iter().filter(|k| !d.v_shown.get(usize::from(*k)).copied().unwrap_or(false)).map(visor_name).collect();
        let tip = tr_args("dw-visor-hidden", &[("tip", tr(tip).into()), ("hidden", hidden.join(", ").into()), ("read", label.as_str().into())]);
        VisorButton { label, read, tip }
    }

    /// The list of diagram `p` that is open, if one is.
    pub(crate) fn open_list(&self, p: PaneId) -> Option<ListId> {
        match self.diag.menu {
            Some(m) if m.pane == p => Some(m.list),
            _ => None,
        }
    }

    /// Runs the click on a toolbar's button (at `button`) of diagram `p`; keeps an open list at its button.
    pub(crate) fn bar_act(&mut self, ctx: &egui::Context, p: PaneId, bar: toolbar::Bar<Act>) {
        let pass = ctx.cumulative_pass_nr();
        if let (Some(r), Some(m)) = (bar.open_at, self.diag.menu.as_mut().filter(|m| m.pane == p)) {
            m.button = Some((r, pass));
        }
        match bar.clicked {
            None => {}
            Some((Act::Cmd(c), _)) => self.diag_cmd(p, c),
            Some((Act::Characteristics, _)) => {
                self.toggle_chars();
                ctx.request_repaint();
            }
            // The button of the open list closes it; the press alone does not (`droplist::show`), so press and release in
            // one pass do the same as in two.
            Some((Act::List(id), _)) if self.open_list(p) == Some(id) => self.diag.menu = None,
            // Another press after the click in the same pass closes what the click would open.
            Some((Act::List(_), _)) if !crate::popmenu::click_ends_pass(ctx) => {}
            Some((Act::List(id), r)) => {
                self.open_diag_menu(p, id, r.left_bottom());
                if let Some(m) = self.diag.menu.as_mut() {
                    m.button = Some((r, pass));
                }
            }
        }
    }

    /// Tells the program where the parts of diagram `p`'s window are, once they are drawn: `bar` the toolbar, `content`
    /// all under it, `diagram` the diagram alone. A press on the diagram gives it the copy focus (`pane_canvas`), a press
    /// on the toolbar or a table gives it to the pane, one on the characteristics to their grid (`pane_grid`).
    pub(crate) fn diag_frame(&mut self, ui: &egui::Ui, p: PaneId, bar: Rect, content: Rect, diagram: Rect) {
        self.geo.pane_canvas.push((p, diagram));
        let i = &mut self.insts[p];
        (i.toolbar, i.content) = (Some(bar), Some(content));
        if self.slots.modal_up {
            return;
        }
        let Some(at) = ui.input(|i| if i.pointer.any_pressed() { crate::widgets::input::press_pos(i) } else { None }) else { return };
        let on_grid = self.geo.pane_grid.iter().any(|(q, r)| *q == p && r.contains(at));
        if bar.union(content).contains(at) && !diagram.contains(at) && !on_grid && ui.ctx().layer_id_at(at) == Some(ui.layer_id()) {
            self.chrome.copy_focus = CopyFocus::Pane(self.dock.docks.host(p));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_arrangement_follows_the_place_and_the_width() {
        use Arrangement::{Below, Beside, Window};
        let docked = Host::Docked;
        for dpi in [96u32, 158] {
            crate::dpi::set(dpi);
            for (host, width, want) in [
                (Host::Free, 1080.0, Window),
                (Host::Free, 640.0, Window),
                (Host::Free, 639.0, Below),
                (Host::Free, 200.0, Below),
                (docked(Edge::Left), 360.0, Below),
                (docked(Edge::Right), 1200.0, Below),
                (docked(Edge::Bottom), 1320.0, Beside),
                (docked(Edge::Top), 480.0, Beside),
                (docked(Edge::Bottom), 479.0, Below),
            ] {
                assert_eq!(arrange(host, s(width)), want, "{host:?} {width} at {dpi}");
            }
        }
        crate::dpi::set(96);
    }

    fn content(w: f32, h: f32) -> Rect {
        Rect::from_min_size(pos2(10.0, 50.0), vec2(w, h))
    }

    /// The parts cover the content, never overlap, and the diagram keeps its least room.
    #[test]
    fn the_parts_share_the_content() {
        for arr in [Arrangement::Window, Arrangement::Below, Arrangement::Beside] {
            for (w, h) in [(1080.0, 672.0), (640.0, 200.0), (360.0, 647.0), (360.0, 160.0), (1320.0, 156.0), (500.0, 100.0)] {
                for rows in [&[1usize, 0][..], &[4, 4], &[5, 1], &[24, 24], &[0, 0]] {
                    let c = content(w, h);
                    let a = areas(arr, c, rows);
                    let what = format!("{arr:?} {w}x{h} {rows:?}: {a:?}");
                    assert!(c.expand(0.01).contains_rect(a.diagram) && a.diagram.width() > 0.0, "{what}");
                    if let Some(p) = a.panel {
                        assert!(c.expand(0.01).contains_rect(p), "{what}");
                        let across = a.diagram.intersect(p);
                        assert!(across.width() < 0.01 || across.height() < 0.01, "{what}");
                        for t in &a.tables.slots {
                            assert!(p.expand(0.01).contains_rect(t.rect), "{what}");
                        }
                    }
                    match arr {
                        Arrangement::Below => assert!(a.diagram.height() >= DIAGRAM_LEAST.min(h) - 0.01, "{what}"),
                        Arrangement::Beside => assert!(a.diagram.width() >= DIAGRAM_LEAST_W - 0.01, "{what}"),
                        Arrangement::Window => assert_eq!(a.panel.unwrap().width(), PANEL_W, "{what}"),
                    }
                }
            }
        }
    }

    /// Docked: four rows a table when there is room; a low pane loses rows first, then the tables.
    #[test]
    fn a_low_docked_pane_loses_rows_first_then_tables() {
        let shown = |h: f32| areas(Arrangement::Below, content(360.0, h), &[9, 9]).tables.slots.iter().map(|t| t.shown).collect::<Vec<_>>();
        assert_eq!(shown(647.0), [4, 4]);
        let mut last = vec![9, 9];
        for h in (100..=647).rev().step_by(3) {
            let n = shown(h as f32);
            assert!(n.iter().all(|&r| (1..=4).contains(&r)) && n.len() <= last.len(), "{h}: {n:?} after {last:?}");
            if n.len() == last.len() {
                assert!(n.iter().zip(&last).all(|(a, b)| a <= b), "{h}: {n:?} after {last:?}");
            } else {
                // One goes only when neither could lose another row.
                assert!(last.iter().all(|&r| r == 1), "{h}: {n:?} after {last:?}");
            }
            last = n;
        }
        assert!(last.is_empty(), "gone at last");
        // Beside each other they cost the diagram no height: a row each down to a header and a row, then none.
        for (h, rows) in [(120.0, vec![2, 2]), (74.0, vec![1, 1]), (70.0, vec![])] {
            let a = areas(Arrangement::Beside, content(1320.0, h), &[9, 9]);
            assert_eq!(a.tables.slots.iter().map(|t| t.shown).collect::<Vec<_>>(), rows, "{h}");
            assert_eq!((a.diagram.height(), a.panel.is_some()), (h, !rows.is_empty()), "the diagram has the whole height");
        }
        // Wide and low at the bottom: a column each, four rows in the start-up height (200 less the caption and toolbar).
        let a = areas(Arrangement::Beside, content(1320.0, 200.0 - 20.0 - 45.0), &[9, 9]);
        assert_eq!(a.tables.slots.len(), 2);
        assert!(a.tables.slots[0].rect.right() <= a.tables.slots[1].rect.left() && a.tables.slots.iter().all(|t| t.shown >= 2), "{a:?}");
    }

    #[test]
    fn the_first_window_lies_in_the_work_area() {
        let at = pos2(800.0, 200.0);
        assert_eq!(first_window(at, None, Vec2::ZERO), Rect::from_min_size(at, vec2(1080.0, 720.0)));
        let frame = vec2(8.0, 31.0);
        let screen = |w: f32, h: f32| Some(Rect::from_min_size(pos2(-10.0, -20.0), vec2(w, h)));
        // Room for it: where the pane was, moved in from the right.
        let r = first_window(at, screen(1920.0, 1040.0), frame);
        assert_eq!((r.min, r.size()), (pos2(1910.0 - 1080.0 - 16.0, 200.0).min(at), vec2(1080.0, 720.0)));
        // A small screen: as large as its work area.
        let r = first_window(at, screen(1024.0, 700.0), frame);
        assert_eq!((r.min, r.size()), (pos2(-10.0, -20.0), vec2(1008.0, 661.0)));
    }
}
