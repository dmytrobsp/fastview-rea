//! Resizing and reordering the channel area with the mouse (design §3.1, the maintainer's decisions of 2026-12-11).
//!
//! - **Lane height**: a press on an analog lane's bottom border (a few `zs` pixels, in the header and in the plot) and
//!   a drag change the lane's height factor live; with several lanes selected and the dragged one among them every
//!   selected lane takes the same height; a group is one lane; a double click on the border gives the default height
//!   back.
//! - **Panel width**: a press on the panel's right edge and a drag change `View/PanelWidth` (100 % units, the document's own) for all
//!   lanes; a double click gives the automatic width back.
//! - **Lane order**: the channels dragged by the header (as to combine them) and dropped near a lane border (not on a
//!   lane's middle, which combines) move there; the insertion line shows where. The order is kept as a place number
//!   per channel (`LaneOrder`, saved in `.set`); a record whose channels have none keeps its own order.
//! - **Added time axes** (`timeaxis`) are lanes here: among the analog-kind lanes one has a place number as they have;
//!   dragged alone, an axis goes to the nearest border of any row, the discrete ones' too.
//! - **Undo** (#394): each finished height drag, double-click reset, lane move, change of the display limits (#533) and
//!   vertical zoom step (on the selected lanes, or with none selected on the document's height), and each finished panel-width drag or reset, is one step
//!   of the document's undo history ([`ViewStep`]).
//!
//! The geometry is plain functions of the lane rectangles so that the painting, the hit tests and the tests read the
//! same numbers; every length is the design's at 100 %, taken through `dpi::zs`.

use crate::app::{ChanKey, Doc};
use crate::timeaxis::AxisPlace;
use crate::oscgeom::Window;
use crate::lanecmd::{LANE_H_MAX, LANE_H_MIN};
use crate::lanes::Row;
use eframe::egui::Pos2;

/// How far a press may be above the border / below it and still grab it (100 % units).
const BORDER_ABOVE: f32 = 3.0;
const BORDER_BELOW: f32 = 2.0;
/// The panel edge's grab band: left of the edge / right of it.
const EDGE_LEFT: f32 = 3.0;
const EDGE_RIGHT: f32 = 1.0;
/// How near a border a drop must end to be an insertion (distinct from the grab band: a drop on a lane's middle
/// combines).
const INSERT_REACH: f32 = 10.0;
/// The narrowest panel the mouse can give (100 % units).
pub const PANEL_DRAG_MIN: f32 = 60.0;

/// A lane-height drag under way.
#[derive(Debug, Clone, PartialEq)]
pub struct LaneResize {
    /// The lanes that take the new height (each as its members): the selected ones when the dragged lane is among
    /// them, else the dragged lane alone.
    pub lanes: Vec<Vec<ChanKey>>,
    /// The pointer's y and the dragged lane's height (px) at the press.
    pub start_y: f32,
    pub start_h: f32,
    /// The least height the dragged lane may take (100 % units): its header's need.
    pub min_h: f32,
    /// The pointer has moved past the slack since the press: only then the height changes (a click changes nothing).
    pub engaged: bool,
    /// The modifiers of the press: a release without a move gives the press back as it was before the grip existed
    /// (a header press selects the lane, a plot press places visor 1).
    pub shift: bool,
    pub ctrl: bool,
    pub press: Pos2,
    /// The document pressed in (`Doc::serial`): with several tab groups every group's view is drawn each frame, and
    /// only the view of this document follows the drag.
    pub doc: u64,
    /// The lanes' heights and places at the press: the release makes the drag one undo step from them (#394).
    pub before: LaneViewState,
}

/// A panel-width drag under way: the pointer's x and the panel's width (px) at the press.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PanelResize {
    pub start_x: f32,
    pub start_w: f32,
    pub engaged: bool,
    pub shift: bool,
    pub ctrl: bool,
    pub press: Pos2,
    /// The document pressed in, as [`LaneResize::doc`].
    pub doc: u64,
    /// The panel's width (`Doc::panel_w`) at the press: the release makes the drag one undo step from it (#394).
    pub before: Option<f32>,
}

/// The last grip click (a press and release in place): where it was and what it would have resized, kept for the
/// double click that follows it, whose first click has by then changed the selection. It counts only for a double
/// click within egui's double-click delay of its release, in the same document (`Doc::serial`), near its place.
#[derive(Debug, Clone, PartialEq)]
pub struct LastGrip {
    pub pos: Pos2,
    /// The lanes (each as its members) a double click resets; `None`: the panel's width.
    pub lanes: Option<Vec<Vec<ChanKey>>>,
    /// The input time of the click's release (s).
    pub time: f64,
    /// The document it was made in.
    pub doc: u64,
}

impl LastGrip {
    /// May a double click at `pos`, at input time `now`, in document `doc`, be this grip click's pair? Only within
    /// `delay` (egui's `max_double_click_delay`) of the release, in the same document and within the grip slack.
    pub fn pairs(&self, pos: Pos2, now: f64, doc: u64, delay: f64) -> bool {
        let near = crate::dpi::zs(GRIP_SLACK);
        self.doc == doc && now - self.time <= delay && (pos.x - self.pos.x).abs() <= near && (pos.y - self.pos.y).abs() <= near
    }
}

/// How far the pointer must move from the press before a grip acts (100 % units), as the channel drag's slack.
pub const GRIP_SLACK: f32 = 2.0;

/// Can this lane's height be set (an analog or formula lane, not a pending pasted one or a discrete row)?
pub fn resizable(doc: &Doc, r: &Row) -> bool {
    match r.key {
        ChanKey::Analog(_) => true,
        ChanKey::Computed(j) => doc.computed.get(j).is_some_and(|c| c.formula != crate::merge_ui::PENDING) && !doc.pending_digital(j),
        ChanKey::Digital(_) | ChanKey::Axis(_) => false,
    }
}

/// The lane whose bottom border `pos` is on, in the view's columns `x_min .. x_max`.
pub fn border_at(doc: &Doc, rows: &[Row], tops: &[f32], pos: Pos2, x_min: f32, x_max: f32) -> Option<usize> {
    if pos.x < x_min || pos.x >= x_max {
        return None;
    }
    let (above, below) = (crate::dpi::zs(BORDER_ABOVE), crate::dpi::zs(BORDER_BELOW));
    rows.iter().zip(tops).position(|(r, &t)| {
        let b = t + r.h;
        resizable(doc, r) && pos.y >= b - above && pos.y < b + below
    })
}

/// Is `pos` on the panel's right edge `left`, in the lanes' rows `top .. bottom`?
pub fn edge_at(pos: Pos2, left: f32, top: f32, bottom: f32) -> bool {
    pos.y >= top && pos.y < bottom && pos.x >= left - crate::dpi::zs(EDGE_LEFT) && pos.x < left + crate::dpi::zs(EDGE_RIGHT)
}

/// The panel width (100 % units) a drag gives: the width at the press plus the pointer's move, rounded, within the
/// narrowest panel and the 40 % of the view the panel may take.
pub fn dragged_panel_width(start_w: f32, dx: f32, view_w: f32) -> f32 {
    let k = crate::dpi::kz();
    let cap = (crate::laneheader::panel_cap(view_w) / k).floor().max(PANEL_DRAG_MIN);
    ((start_w + dx) / k).round().clamp(PANEL_DRAG_MIN, cap)
}

/// Where a dragged channel set would land at height `y`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DropZone {
    /// On a lane (its row index): the channels are combined with it.
    Lane(usize),
    /// Between lanes: the channels are inserted before row `slot` (`rows.len()`-ish: after the last analog lane).
    Between(usize),
}

/// The drop zone at height `y` for a drag of channels: near a border of the analog lanes (the last analog lane's bottom border, which is the
/// first discrete row's top, included) an insertion; on an analog lane's middle a combine; anywhere else nothing
/// (discrete rows take no drop and cannot be reordered).
pub fn drop_zone(doc: &Doc, rows: &[Row], tops: &[f32], y: f32) -> Option<DropZone> {
    let analog = rows.iter().take_while(|r| doc.in_analog_part(r)).count();
    let reach = crate::dpi::zs(INSERT_REACH);
    let border = |s: usize| if s < analog { tops[s] } else { tops[analog - 1] + rows[analog - 1].h };
    if analog > 0 {
        // The nearest border within reach (the earlier one on a tie).
        let near = (0..=analog).map(|s| (s, (border(s) - y).abs())).filter(|&(_, d)| d < reach).min_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((s, _)) = near {
            return Some(DropZone::Between(s));
        }
    }
    rows.iter().zip(tops).take(analog).position(|(r, &t)| y >= t && y < t + r.h).map(DropZone::Lane)
}

/// The drop zone at height `y` for a drag of added time axes alone: the nearest border of any row. An axis is combined
/// with nothing, so a lane's middle moves it too.
pub fn axis_drop_zone(rows: &[Row], tops: &[f32], y: f32) -> Option<DropZone> {
    let near = |s: &usize| (insertion_y(rows, tops, *s) - y).abs();
    (!rows.is_empty()).then(|| (0..=rows.len()).min_by(|a, b| near(a).total_cmp(&near(b))).map(DropZone::Between)).flatten()
}

/// The y of the insertion line for `slot`.
pub fn insertion_y(rows: &[Row], tops: &[f32], slot: usize) -> f32 {
    if slot < rows.len() { tops[slot] } else { tops.last().copied().unwrap_or(0.0) + rows.last().map_or(0.0, |r| r.h) }
}

/// What a [`LaneViewState`] holds of one lane; a value that is `None` is one the state does not touch.
#[derive(Debug, Clone, Copy, PartialEq)]
struct LaneView {
    height: Option<Option<f32>>,
    order: Option<Option<i32>>,
    /// The display limits, as [`crate::app::ChanView::window`] keeps them.
    window: Option<Option<Window>>,
}

impl LaneView {
    fn of(height: Option<f32>, order: Option<i32>, window: Option<Window>) -> LaneView {
        LaneView { height: Some(height), order: Some(order), window: Some(window) }
    }

    /// The values that `other` has different; `None` when it has none.
    fn unlike(&self, other: &LaneView) -> Option<LaneView> {
        let v = LaneView {
            height: self.height.filter(|_| self.height != other.height),
            order: self.order.filter(|_| self.order != other.order),
            window: self.window.filter(|_| self.window != other.window),
        };
        (self != other).then_some(v)
    }

    fn put(&self, height: &mut Option<f32>, order: &mut Option<i32>, window: &mut Option<Window>) {
        *height = self.height.unwrap_or(*height);
        *order = self.order.unwrap_or(*order);
        *window = self.window.unwrap_or(*window);
    }
}

/// The lanes' heights, places and display limits (see [`Doc::lane_view_state`]): what an undo of a record step leaves
/// alone, and, cut down to what a change touched, both sides of a lane step ([`ViewStep::Lanes`]).
#[derive(Debug, Clone, PartialEq)]
pub struct LaneViewState {
    /// The file channels' ids, by which the state finds its channels again after a merge.
    ids: Vec<String>,
    /// Each file channel's; `None`: the state does not touch the channel.
    chans: Vec<Option<LaneView>>,
    /// The formula channels' (by name). Formula channels are added and deleted outside the history, so a place in the
    /// list may name another formula by the time a step is undone; a name never does. A formula renamed between a lane
    /// step and its undo is not found: that lane keeps what it has.
    computed: Vec<(String, LaneView)>,
    /// The added time axes' places, by id.
    axes: Vec<(u32, AxisPlace)>,
    /// The discrete channels' names in the file ([`Doc::file_key`]), which a rename leaves, by which an axis among them finds
    /// its place again after a merge.
    digital: Vec<String>,
}

impl LaneViewState {
    /// The state without the places, for a record step that gave them itself: they stay the step's own.
    pub(crate) fn without_places(mut self) -> LaneViewState {
        for v in self.chans.iter_mut().flatten().chain(self.computed.iter_mut().map(|c| &mut c.1)) {
            v.order = None;
        }
        self.axes.clear();
        self
    }
}

/// A finished change of the view that is one undo step (#394): a lane-height drag or reset (every lane it acted on
/// together), a lane move, a vertical zoom step on the selected lanes, a change of the display limits (#533); a vertical zoom step with no lane selected; a
/// panel-width drag or reset. It holds only what the change touched, as it was before and after, so undoing it leaves
/// alone every other lane and every change made outside the history.
///
/// A load of the settings from a file is no change outside the history: it is a step of its own
/// ([`crate::app::UndoStep::Settings`], #478) whose undo gives back the lanes, the panel width, the height and every
/// other value from before the load. A view step from before a load is thus undone over the values it left, never
/// over the loaded ones.
#[derive(Debug, Clone, PartialEq)]
pub enum ViewStep {
    Lanes { before: Box<LaneViewState>, after: Box<LaneViewState> },
    /// The channel panel's width (`Doc::panel_w`).
    Panel { before: Option<f32>, after: Option<f32> },
    /// The document's lane height at 100 % (`Doc::y_analog`, `View/YAnalogSize`), which every lane's factor scales.
    Height { before: f32, after: f32 },
}

impl ViewStep {
    /// The lane step from `before` to `after` (both of the same document, taken around one change), cut down to the
    /// heights, places and limits that changed; `None` when none did.
    pub(crate) fn lanes(before: LaneViewState, after: LaneViewState) -> Option<ViewStep> {
        if before.ids != after.ids || before.chans.len() != after.chans.len() {
            return None;
        }
        let cut = |s: &LaneViewState, other: &LaneViewState| LaneViewState {
            ids: s.ids.clone(),
            chans: s.chans.iter().zip(&other.chans).map(|(c, o)| c.as_ref()?.unlike(o.as_ref()?)).collect(),
            computed: s.computed.iter().filter_map(|(n, c)| Some((n.clone(), c.unlike(&other.computed.iter().find(|o| o.0 == *n)?.1)?))).collect(),
            axes: s.axes.iter().filter(|a| other.axes.iter().any(|o| o.0 == a.0 && o.1 != a.1)).copied().collect(),
            digital: s.digital.clone(),
        };
        let (b, a) = (cut(&before, &after), cut(&after, &before));
        (a.chans.iter().any(Option::is_some) || !a.computed.is_empty() || !a.axes.is_empty()).then_some(ViewStep::Lanes { before: Box::new(b), after: Box::new(a) })
    }

    /// The panel step, `None` when the width did not change.
    pub(crate) fn panel(before: Option<f32>, after: Option<f32>) -> Option<ViewStep> {
        (before != after).then_some(ViewStep::Panel { before, after })
    }

    /// The document-height step, `None` when the height did not change (a zoom at its limit).
    pub(crate) fn height(before: f32, after: f32) -> Option<ViewStep> {
        (before != after).then_some(ViewStep::Height { before, after })
    }
}

impl Doc {
    /// The lanes a height drag (or reset) on the lane with `members` acts on: every selected lane when it is one of
    /// them, else only it.
    pub fn resize_targets(&self, members: &[ChanKey]) -> Vec<Vec<ChanKey>> {
        let selected = self.selected_lanes();
        if selected.iter().any(|l| l.first() == members.first()) { selected } else { vec![members.to_vec()] }
    }

    /// Gives the lanes the height `h` (100 % units, within the limits the vertical zoom has) as a factor of the
    /// document's height (`y_analog`, `View/YAnalogSize`); that height itself is no factor.
    pub fn set_lane_heights(&mut self, lanes: &[Vec<ChanKey>], h: f32) {
        let y_analog = self.y_analog;
        let h = h.round().clamp(LANE_H_MIN, LANE_H_MAX);
        let f = (y_analog > 0.0 && (h - y_analog.round()).abs() >= 0.5).then(|| h / y_analog);
        for m in lanes.iter().flatten() {
            self.set_height_factor(*m, f);
        }
    }

    /// The lanes follow the document's height again.
    pub fn reset_lane_heights(&mut self, lanes: &[Vec<ChanKey>]) {
        for m in lanes.iter().flatten() {
            self.set_height_factor(*m, None);
        }
    }

    /// Every channel's place number: whether a change gave them any.
    pub(crate) fn lane_orders(&self) -> Vec<Option<i32>> {
        self.chans.iter().map(|c| c.order).chain(self.computed.iter().map(|c| c.order)).collect()
    }

    fn lane_order_of(&self, k: ChanKey) -> Option<i32> {
        match k {
            ChanKey::Analog(i) => self.chans.get(i)?.order,
            ChanKey::Computed(j) => self.computed.get(j)?.order,
            ChanKey::Digital(_) => None,
            ChanKey::Axis(id) => match self.axis(id)?.place {
                AxisPlace::Analog(order) => order,
                AxisPlace::Discrete { .. } => None,
            },
        }
    }

    fn pending_lane(&self, k: ChanKey) -> bool {
        matches!(k, ChanKey::Computed(j) if self.computed.get(j).is_none_or(|c| c.formula == crate::merge_ui::PENDING))
    }

    /// The upper part of the view from top to bottom, hidden lanes too: the analog-kind channels and the added time axes
    /// among them.
    pub fn analog_part(&self) -> Vec<ChanKey> {
        let mut list = self.kind0_order();
        list.extend(self.analog_axes());
        self.apply_lane_order(list)
    }

    /// The record's analog-kind order (`list`, [`Doc::kind0_order`]) with the places the mouse gave: the channels that
    /// have one fill the slots of the channels that are not pasted, sorted by it, the ones without after them in the
    /// record's order; a pasted lane keeps its slot. Without any place the list stands.
    fn apply_lane_order(&self, mut list: Vec<ChanKey>) -> Vec<ChanKey> {
        if !list.iter().any(|&k| !self.pending_lane(k) && self.lane_order_of(k).is_some()) {
            return list;
        }
        let pending_before = |k: ChanKey| match k {
            ChanKey::Computed(j) => self.computed.get(j).and_then(|c| c.before),
            _ => None,
        };
        let slots: Vec<usize> = (0..list.len()).filter(|&t| !self.pending_lane(list[t])).collect();
        let mut vals: Vec<ChanKey> = slots.iter().map(|&t| list[t]).collect();
        vals.sort_by_key(|&k| self.lane_order_of(k).unwrap_or(i32::MAX));
        for (&s, v) in slots.iter().zip(vals) {
            list[s] = v;
        }
        // A pasted lane is drawn right before the channel it will be merged before, wherever that went.
        let pend: Vec<ChanKey> = list.iter().copied().filter(|&k| self.pending_lane(k)).collect();
        for p in pend {
            if let Some(anchor) = pending_before(p).filter(|a| list.contains(a) && !self.pending_lane(*a)) {
                list.retain(|&k| k != p);
                let at = list.iter().position(|&k| k == anchor).unwrap_or(list.len());
                list.insert(at, p);
            }
        }
        list
    }

    /// After a merge: the channels `merged` (which came in without a place) take the place their lane was drawn at,
    /// right before `anchor`, when the lanes have places at all; every channel is ranked again from the order that gives.
    pub fn rank_merged(&mut self, merged: &[ChanKey], anchor: Option<ChanKey>) {
        let mut list = self.analog_part();
        if !list.iter().any(|&k| self.lane_order_of(k).is_some()) {
            return;
        }
        if let Some(at) = anchor.and_then(|a| list.iter().position(|&k| k == a)) {
            list.retain(|k| !merged.contains(k));
            let at = list.iter().position(|&k| Some(k) == anchor).unwrap_or(at);
            for (n, &m) in merged.iter().enumerate() {
                list.insert(at + n, m);
            }
        }
        self.set_ranks(&list);
    }

    /// The upper part of the view goes in the order `list`: every lane gets its place in it, unless it is that order
    /// anyway.
    pub(crate) fn keep_lane_order(&mut self, list: &[ChanKey]) {
        if self.analog_part() != list {
            self.set_ranks(list);
        }
    }

    fn set_ranks(&mut self, list: &[ChanKey]) {
        let ranked: Vec<(usize, ChanKey)> = list.iter().copied().enumerate().filter(|(_, k)| !self.pending_lane(*k)).collect();
        for (t, k) in ranked {
            match k {
                ChanKey::Analog(i) => self.chans[i].order = Some(t as i32),
                ChanKey::Computed(j) => self.computed[j].order = Some(t as i32),
                ChanKey::Digital(_) => {}
                ChanKey::Axis(id) => {
                    if let Some(a) = self.axis_mut(id) {
                        a.place = AxisPlace::Analog(Some(t as i32));
                    }
                }
            }
        }
    }

    /// Moves the lanes of the channels `keys` (each lane with its group) before row `slot` of the lane layout
    /// ([`DropZone::Between`]), keeping their relative order. Added time axes among them move along; alone they can go
    /// among the discrete rows too. Returns whether the order changed.
    pub fn move_lanes(&mut self, keys: &[ChanKey], slot: usize) -> bool {
        let rows = crate::lanes::lane_layout(self);
        let upper = rows.iter().take_while(|r| self.in_analog_part(r)).count();
        let axes: Vec<u32> = keys.iter().filter_map(|k| if let ChanKey::Axis(id) = k { Some(*id) } else { None }).collect();
        if slot > upper && !axes.is_empty() && axes.len() == keys.len() {
            return self.move_axes_among_discrete(&axes, &rows, slot);
        }
        let axis = |t: usize| matches!(rows[t].key, ChanKey::Axis(_));
        let moved = |t: usize| (axis(t) && keys.contains(&rows[t].key)) || rows[t].members.iter().any(|m| keys.contains(m));
        // The lanes of the upper part, and an axis that comes into it from the discrete rows.
        let movable: Vec<bool> = (0..rows.len()).map(|t| if axis(t) { t < upper || moved(t) } else { t < upper && !self.pending_lane(rows[t].key) }).collect();
        let moved = |t: usize| movable[t] && moved(t);
        let block: Vec<usize> = (0..rows.len()).filter(|&t| moved(t)).collect();
        if block.is_empty() {
            return false;
        }
        // Axes at the top of the discrete rows dropped on that very border stay where they are.
        if slot == upper && block.iter().enumerate().all(|(n, &t)| t == upper + n) {
            return false;
        }
        let rest: Vec<usize> = (0..rows.len()).filter(|&t| movable[t] && !moved(t)).collect();
        let at = rest.iter().filter(|&&t| t < slot).count();
        let mut lanes = rest;
        lanes.splice(at..at, block);
        let flat: Vec<ChanKey> = lanes.iter().flat_map(|&t| if axis(t) { vec![rows[t].key] } else { rows[t].members.clone() }).collect();
        let shown: std::collections::HashSet<ChanKey> = flat.iter().copied().collect();
        let mut full = self.analog_part();
        full.extend(flat.iter().filter(|k| !full.contains(k)).copied().collect::<Vec<_>>());
        let spots: Vec<usize> = (0..full.len()).filter(|&t| shown.contains(&full[t])).collect();
        if spots.len() != flat.len() {
            return false;
        }
        let mut next = full.clone();
        for (&s, &k) in spots.iter().zip(&flat) {
            next[s] = k;
        }
        // Nothing moved: no place is written and the document is not touched.
        if next == full && (upper..rows.len()).all(|t| !moved(t)) {
            return false;
        }
        self.set_ranks(&next);
        true
    }

    fn digital_keys(&self) -> Vec<String> {
        let na = self.osc.analog.len();
        (0..self.osc.digital.len()).map(|i| self.file_key(na + i)).collect()
    }

    /// Every lane's height, place and display limits. An undo of a record step must not take them back (they change by lane steps
    /// only), so they are read before the snapshot is put in and given again after it (computed channels by name); a
    /// lane step keeps this state, cut down, from before and after its change ([`ViewStep::lanes`]).
    pub(crate) fn lane_view_state(&self) -> LaneViewState {
        LaneViewState {
            ids: self.osc.analog.iter().map(|a| a.id.clone()).collect(),
            chans: self.chans.iter().map(|c| Some(LaneView::of(c.height, c.order, c.window))).collect(),
            computed: self.computed.iter().map(|c| (c.name.clone(), LaneView::of(c.height, c.order, c.window))).collect(),
            axes: self.axes.iter().map(|a| (a.id, a.place)).collect(),
            digital: self.digital_keys(),
        }
    }

    /// The state goes back channel by channel. While the file channel list keeps its length (every undo step but a
    /// merge's) a channel is the one at the same index: its id may have changed since the snapshot (a rename is no
    /// undo step), its index has not. A merge changes the length: then a channel is known by its id, while the ids are
    /// unique in both lists, and takes its own state wherever it now stands; a channel the saved state does not know
    /// (or does not touch) keeps what it has, as do all of them when ids repeat.
    pub(crate) fn put_lane_view_state(&mut self, s: &LaneViewState) {
        let ids: Vec<&str> = self.osc.analog.iter().map(|a| a.id.as_str()).collect();
        let mut ranked = true;
        let unique = |v: &[&str]| v.iter().collect::<std::collections::HashSet<_>>().len() == v.len();
        let saved: Vec<&str> = s.ids.iter().map(String::as_str).collect();
        if ids.len() == saved.len() {
            for (c, v) in self.chans.iter_mut().zip(&s.chans) {
                if let Some(v) = v {
                    v.put(&mut c.height, &mut c.order, &mut c.window);
                }
            }
        } else if unique(&ids) && unique(&saved) {
            let at: std::collections::HashMap<&str, usize> = saved.iter().enumerate().map(|(k, &id)| (id, k)).collect();
            for (c, id) in self.chans.iter_mut().zip(&ids) {
                if let Some(v) = at.get(id).and_then(|&k| s.chans[k]) {
                    v.put(&mut c.height, &mut c.order, &mut c.window);
                }
            }
        } else {
            ranked = false;
        }
        for c in &mut self.computed {
            if let Some((_, v)) = s.computed.iter().find(|(n, _)| *n == c.name) {
                v.put(&mut c.height, &mut c.order, &mut c.window);
            }
        }
        // The axes' places. A step across a merge has them in this document's numbers (`a.place`, as the record's side of the
        // step left it) and in the other list's (`s`); the second is taken only for what can be told from it.
        let (now, was) = (self.digital_keys(), &s.digital);
        let same_list = was.len() == now.len();
        for a in &mut self.axes {
            let Some(&(_, place)) = s.axes.iter().find(|p| p.0 == a.id) else { continue };
            match place {
                // Its number counts among the channels' ones: without those it means nothing.
                AxisPlace::Analog(_) if ranked => a.place = place,
                AxisPlace::Discrete { .. } if same_list => a.place = place,
                AxisPlace::Discrete { before, order } => {
                    // Merged channels come in below an axis at their place: one under the same channel has not been moved.
                    let above = |list: &[String], before: usize| before.checked_sub(1).and_then(|i| list.get(i)).cloned();
                    let stayed = matches!(a.place, AxisPlace::Discrete { before: b, .. } if above(&now, b.min(now.len())) == above(was, before.min(was.len())));
                    if !stayed {
                        // Before the same channel; the end stays the end.
                        let before = was.get(before).map_or(now.len(), |id| now.iter().position(|n| n == id).unwrap_or(before.min(now.len())));
                        a.place = AxisPlace::Discrete { before, order };
                    }
                }
                _ => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::{App, Command};
    use crate::testkit::demo_app;
    use eframe::egui::Rect;

    fn rows_tops(app: &App) -> (Vec<Row>, Vec<f32>) {
        let rows = crate::lanes::lane_layout(app.active_doc().unwrap());
        let mut y = 0.0;
        let tops = rows.iter().map(|r| {
            let t = y;
            y += r.h;
            t
        });
        let tops = tops.collect();
        (rows, tops)
    }

    fn keys(app: &App) -> Vec<ChanKey> {
        crate::lanes::lane_layout(app.active_doc().unwrap()).iter().map(|r| r.key).collect()
    }

    #[test]
    fn the_border_band_is_a_few_pixels_at_every_scale() {
        for (dpi, zoom) in [(96u32, 1.0f32), (158, 1.5)] {
            crate::dpi::set(dpi);
            crate::dpi::with_zoom(zoom, || {
                let app = demo_app();
                let (rows, tops) = rows_tops(&app);
                let doc = app.active_doc().unwrap();
                let b = tops[0] + rows[0].h;
                let (a, e) = (crate::dpi::zs(3.0), crate::dpi::zs(2.0));
                let hit = |y: f32| border_at(doc, &rows, &tops, Pos2::new(50.0, y), 0.0, 400.0);
                assert_eq!(hit(b - a), Some(0), "the top of the band");
                assert_eq!(hit(b + e - 0.5), Some(0), "the bottom of the band");
                assert_eq!(hit(b - a - 1.0), None);
                assert_eq!(hit(b + e), None);
                assert_eq!(border_at(doc, &rows, &tops, Pos2::new(500.0, b), 0.0, 400.0), None, "outside the view's columns");
                let last = rows.len() - 1;
                assert!(rows[last..].iter().all(|r| !resizable(doc, r)) || border_at(doc, &rows, &tops, Pos2::new(50.0, tops[last] + rows[last].h), 0.0, 400.0).is_some());
            });
        }
        crate::dpi::set(96);
    }

    #[test]
    fn a_discrete_rows_border_is_not_a_grip() {
        let app = demo_app();
        let (rows, tops) = rows_tops(&app);
        let doc = app.active_doc().unwrap();
        let li = rows.iter().position(|r| matches!(r.key, ChanKey::Digital(_))).expect("the demo has a discrete row");
        assert_eq!(border_at(doc, &rows, &tops, Pos2::new(50.0, tops[li] + rows[li].h - 1.0), 0.0, 400.0), None);
    }

    #[test]
    fn the_edge_band_is_on_the_panels_right_edge() {
        crate::dpi::set(96);
        let p = |x: f32, y: f32| edge_at(Pos2::new(x, y), 300.0, 0.0, 500.0);
        assert!(p(297.0, 10.0) && p(300.0, 10.0));
        assert!(!p(296.0, 10.0) && !p(301.0, 10.0) && !p(300.0, 500.0));
    }

    #[test]
    fn the_dragged_panel_width_is_clamped_to_the_minimum_and_the_cap() {
        crate::dpi::set(96);
        assert_eq!(dragged_panel_width(274.0, 30.0, 2000.0), 304.0);
        assert_eq!(dragged_panel_width(274.0, -500.0, 2000.0), PANEL_DRAG_MIN);
        assert_eq!(dragged_panel_width(274.0, 900.0, 2000.0), 800.0, "40 % of the view");
        crate::dpi::set(158);
        crate::dpi::with_zoom(1.5, || {
            let k = crate::dpi::kz();
            assert_eq!(dragged_panel_width(274.0 * k, 0.0, 4000.0), 274.0);
            assert_eq!(dragged_panel_width(274.0 * k, 5000.0, 2000.0), (800.0 / k).floor());
        });
        crate::dpi::set(96);
    }

    /// #394: a vertical zoom step on the selected lanes is one undo step for all of them; with no lane selected it
    /// changes the document's height (`YAnalogSize`), which is one step of its own: undo gives the height back and
    /// writes it into the document's settings, redo applies it again.
    #[test]
    fn a_zoom_step_on_the_selected_lanes_is_one_undo_step() {
        let mut app = demo_app();
        let d = app.active_doc_mut().unwrap();
        d.chans[1].height = Some(1.2);
        d.selection = [ChanKey::Analog(0), ChanKey::Analog(1)].into();
        let factors = |app: &App| app.active_doc().unwrap().chans.iter().map(|c| c.height).collect::<Vec<_>>();
        let before = factors(&app);
        app.dispatch(Command::ZoomY(true));
        let zoomed = factors(&app);
        assert!(zoomed[0].is_some() && zoomed[1] > before[1] && zoomed[2..] == before[2..]);
        assert_eq!(app.active_doc().unwrap().undo.len(), 1);
        app.dispatch(Command::Undo);
        assert_eq!(factors(&app), before);
        app.dispatch(Command::Redo);
        assert_eq!(factors(&app), zoomed);
        app.active_doc_mut().unwrap().selection.clear();
        let y = app.active_doc().unwrap().y_analog;
        app.dispatch(Command::ZoomY(true));
        let up = crate::oscgeom::lane_zoom(y, true);
        let doc = |app: &App| {
            let d = app.active_doc().unwrap();
            let stored = d.set.tree.section("View").and_then(|s| s.attrs.get("YAnalogSize").cloned());
            (d.y_analog, stored, d.undo.len(), d.redo.len())
        };
        let text = |y: f32| Some(format!("{}", y.round() as i32));
        assert_eq!(doc(&app), (up, text(up), 2, 0), "the document's height is a step");
        assert_eq!(factors(&app), zoomed, "the lanes keep their factors");
        app.dispatch(Command::Undo);
        assert_eq!(doc(&app), (y, text(y), 1, 1), "undone: the height and its stored number");
        assert_eq!(factors(&app), zoomed, "the lane step before it stays");
        app.dispatch(Command::Redo);
        assert_eq!(doc(&app), (up, text(up), 2, 0), "redone");
        app.dispatch(Command::Undo);
        app.dispatch(Command::Undo);
        assert_eq!((doc(&app), factors(&app)), ((y, text(y), 0, 2), before), "both steps undone in turn");
        // Each step (a button press, a wheel notch) is a step of its own, like the selected lanes'; one at the limit
        // changes nothing and makes none.
        let mut app = demo_app();
        app.active_doc_mut().unwrap().selection.clear();
        app.active_doc_mut().unwrap().set_y_analog(510.0);
        app.dispatch(Command::ZoomY(true));
        assert_eq!((app.active_doc().unwrap().y_analog, app.active_doc().unwrap().undo.len()), (510.0, 0), "no step above 500");
        app.dispatch(Command::ZoomY(false));
        app.dispatch(Command::ZoomY(false));
        assert_eq!(app.active_doc().unwrap().undo.len(), 2);
        app.dispatch(Command::Undo);
        assert_eq!(app.active_doc().unwrap().y_analog, crate::oscgeom::lane_zoom(510.0, false));
    }

    /// #394 (final review): a lane's border dragged (a lane step), the selection cleared and the document zoomed in:
    /// Ctrl+Z takes back the zoom, not the drag, and Ctrl+Y applies the zoom again.
    #[test]
    fn an_undo_after_a_document_zoom_takes_back_the_zoom_not_the_drag_before_it() {
        let mut app = demo_app();
        let serial = app.active_doc().unwrap().serial;
        app.active_doc_mut().unwrap().selection = [ChanKey::Analog(0)].into();
        app.lane_step(serial, |d| d.set_lane_heights(&[vec![ChanKey::Analog(0)]], 140.0));
        let dragged = app.active_doc().unwrap().chans[0].height;
        assert!(dragged.is_some());
        app.active_doc_mut().unwrap().selection.clear();
        let y = app.active_doc().unwrap().y_analog;
        app.dispatch(Command::ZoomY(true));
        let up = crate::oscgeom::lane_zoom(y, true);
        let state = |app: &App| (app.active_doc().unwrap().y_analog, app.active_doc().unwrap().chans[0].height);
        assert_eq!(state(&app), (up, dragged));
        app.dispatch(Command::Undo);
        assert_eq!(state(&app), (y, dragged), "the zoom is undone, the drag stays");
        app.dispatch(Command::Redo);
        assert_eq!(state(&app), (up, dragged), "the zoom again");
        app.dispatch(Command::Undo);
        app.dispatch(Command::Undo);
        assert_eq!(state(&app), (y, None), "then the drag");
    }

    /// #394 (final review): a document zoom clears the redo history. Zoom the selected lanes, undo, clear the
    /// selection, zoom the whole document: Ctrl+Y then has nothing to apply, so the old lane step never lands on a
    /// height it did not see.
    #[test]
    fn a_document_zoom_clears_the_redo_history() {
        let mut app = demo_app();
        app.active_doc_mut().unwrap().selection = [ChanKey::Analog(0)].into();
        app.dispatch(Command::ZoomY(true));
        assert!(app.active_doc().unwrap().chans[0].height.is_some());
        app.dispatch(Command::Undo);
        assert_eq!((app.active_doc().unwrap().chans[0].height, app.active_doc().unwrap().redo.len()), (None, 1));
        app.active_doc_mut().unwrap().selection.clear();
        let y = app.active_doc().unwrap().y_analog;
        app.dispatch(Command::ZoomY(true));
        let up = crate::oscgeom::lane_zoom(y, true);
        assert!(app.active_doc().unwrap().redo.is_empty(), "the document zoom cleared the redo of the lane step");
        app.dispatch(Command::Redo);
        assert_eq!((app.active_doc().unwrap().chans[0].height, app.active_doc().unwrap().y_analog), (None, up), "nothing to redo");
    }

    /// #394 (review): a new step clears the redo history in both mixes — a lane step after an undone record step, a
    /// record step after an undone lane step — and the redo then does nothing.
    #[test]
    fn a_new_step_clears_the_redo_history_whatever_its_kind() {
        let mut app = demo_app();
        app.snapshot_undo();
        app.append_computed(&[("X".into(), "Ua*2".into())]).unwrap();
        app.dispatch(Command::Undo);
        assert_eq!((app.active_doc().unwrap().computed.len(), app.active_doc().unwrap().redo.len()), (0, 1));
        app.active_doc_mut().unwrap().selection = [ChanKey::Analog(0)].into();
        app.dispatch(Command::ZoomY(true));
        let zoomed = app.active_doc().unwrap().chans[0].height;
        assert!(zoomed.is_some());
        assert!(app.active_doc().unwrap().redo.is_empty(), "the lane step cleared the redo of the record step");
        app.dispatch(Command::Redo);
        assert_eq!((app.active_doc().unwrap().computed.len(), app.active_doc().unwrap().chans[0].height), (0, zoomed), "nothing to redo");
        app.dispatch(Command::Undo);
        assert_eq!((app.active_doc().unwrap().chans[0].height, app.active_doc().unwrap().redo.len()), (None, 1));
        app.snapshot_undo();
        assert!(app.active_doc().unwrap().redo.is_empty(), "the record step cleared the redo of the lane step");
        app.dispatch(Command::Redo);
        assert_eq!(app.active_doc().unwrap().chans[0].height, None, "nothing to redo");
    }

    /// #394 (review): a formula lane in a lane step goes back and forth with it, and an undo of a step on a file lane
    /// leaves a formula lane changed since outside the history alone.
    #[test]
    fn a_lane_step_carries_formula_lanes_and_leaves_the_others() {
        let mut app = demo_app();
        app.append_computed(&[("X".into(), "Ua*2".into()), ("Y".into(), "Ua*3".into())]).unwrap();
        let serial = app.active_doc().unwrap().serial;
        app.lane_step(serial, |d| d.set_lane_heights(&[vec![ChanKey::Computed(0)]], 150.0));
        let x = app.active_doc().unwrap().computed[0].height;
        assert!(x.is_some());
        app.lane_step(serial, |d| d.set_lane_heights(&[vec![ChanKey::Analog(0)]], 140.0));
        app.active_doc_mut().unwrap().computed[1].height = Some(1.5);
        let formula = |app: &App| app.active_doc().unwrap().computed.iter().map(|c| c.height).collect::<Vec<_>>();
        app.dispatch(Command::Undo);
        assert_eq!((app.active_doc().unwrap().chans[0].height, formula(&app)), (None, vec![x, Some(1.5)]), "Y keeps its height");
        app.dispatch(Command::Undo);
        assert_eq!(formula(&app), vec![None, Some(1.5)], "X's step is undone, Y stays");
        app.dispatch(Command::Redo);
        assert_eq!(formula(&app), vec![x, Some(1.5)]);
    }

    /// #394, #533: «Повернути до початкового розміру» (the ribbon's and the lane menu's) is one undo step for the
    /// lane heights and the display limits it clears.
    #[test]
    fn the_reset_zoom_is_one_undo_step_for_the_lane_heights_and_the_limits() {
        for menu in [false, true] {
            let mut app = demo_app();
            let d = app.active_doc_mut().unwrap();
            d.chans[0].height = Some(1.4);
            d.chans[1].height = Some(0.8);
            let w = Some(crate::oscgeom::Window { lo: -1.0, hi: 1.0, kind: 0 });
            d.chans[0].window = w;
            d.selection = [ChanKey::Analog(0), ChanKey::Analog(1)].into();
            if menu {
                app.run_menu_cmd(0, crate::lanes::MenuCmd::ResetZoom);
            } else {
                app.dispatch(Command::ResetZoom);
            }
            let d = app.active_doc().unwrap();
            assert_eq!((d.chans[0].height, d.chans[1].height, d.chans[0].window.is_none(), d.undo.len()), (None, None, true, 1), "menu {menu}");
            app.dispatch(Command::Undo);
            let d = app.active_doc().unwrap();
            assert_eq!((d.chans[0].height, d.chans[1].height), (Some(1.4), Some(0.8)), "menu {menu}");
            assert_eq!((d.chans[0].window, d.chans[1].window), (w, None), "menu {menu}: the limits are back");
            app.dispatch(Command::Redo);
            let d = app.active_doc().unwrap();
            assert_eq!((d.chans[0].height, d.chans[1].height, d.chans[0].window), (None, None, None), "menu {menu}");
        }
    }

    /// #394: a lane step keeps only what it changed of the lanes it changed; nothing changed, no step.
    #[test]
    fn a_lane_step_holds_only_the_changed_lanes() {
        let mut app = demo_app();
        let d = app.active_doc_mut().unwrap();
        let s0 = d.lane_view_state();
        assert_eq!(ViewStep::lanes(s0.clone(), d.lane_view_state()), None);
        d.chans[2].height = Some(2.0);
        let Some(ViewStep::Lanes { before, after }) = ViewStep::lanes(s0, d.lane_view_state()) else { panic!("a step") };
        assert_eq!(after.chans.iter().filter(|c| c.is_some()).count(), 1);
        let height = |h| Some(LaneView { height: Some(h), order: None, window: None });
        assert_eq!((before.chans[2], after.chans[2]), (height(None), height(Some(2.0))));
        assert_eq!(ViewStep::panel(Some(300.0), Some(300.0)), None);
    }

    #[test]
    fn a_drop_on_a_lanes_middle_combines_and_near_a_border_inserts() {
        crate::dpi::set(96);
        let app = demo_app();
        let (rows, tops) = rows_tops(&app);
        let doc = app.active_doc().unwrap();
        let n = rows.iter().take_while(|r| !crate::lanes::is_discrete(doc, r)).count();
        assert!(n >= 2);
        let mid = tops[1] + rows[1].h / 2.0;
        assert_eq!(drop_zone(doc, &rows, &tops, mid), Some(DropZone::Lane(1)));
        assert_eq!(drop_zone(doc, &rows, &tops, tops[1] + 4.0), Some(DropZone::Between(1)));
        assert_eq!(drop_zone(doc, &rows, &tops, tops[1] - 4.0), Some(DropZone::Between(1)));
        assert_eq!(drop_zone(doc, &rows, &tops, tops[0] + 2.0), Some(DropZone::Between(0)), "above the first lane");
        let bottom = tops[n - 1] + rows[n - 1].h;
        assert_eq!(drop_zone(doc, &rows, &tops, bottom - 2.0), Some(DropZone::Between(n)), "below the last analog lane");
        assert_eq!(drop_zone(doc, &rows, &tops, bottom + 2.0), Some(DropZone::Between(n)));
        if n < rows.len() {
            let d = n;
            assert_eq!(drop_zone(doc, &rows, &tops, tops[d] + rows[d].h / 2.0), None, "a discrete row takes no drop");
        }
        assert!((insertion_y(&rows, &tops, 1) - tops[1]).abs() < 1e-3 && insertion_y(&rows, &tops, rows.len()) > tops[n - 1]);
        let _ = Rect::NOTHING;
    }

    #[test]
    fn moving_a_lane_between_lanes_reorders_them_and_keeps_the_rest() {
        crate::dpi::set(96);
        let mut app = demo_app();
        let before = keys(&app);
        let analog: Vec<ChanKey> = before.iter().copied().filter(|k| !matches!(k, ChanKey::Digital(_))).collect();
        assert!(analog.len() >= 3);
        let d = app.active_doc_mut().unwrap();
        assert!(d.move_lanes(&[analog[0]], 2), "the first lane goes between the second and the third");
        let after = keys(&app);
        let mut want = analog.clone();
        let first = want.remove(0);
        want.insert(1, first);
        assert_eq!(after.iter().copied().filter(|k| !matches!(k, ChanKey::Digital(_))).collect::<Vec<_>>(), want);
        assert_eq!(after.iter().copied().filter(|k| matches!(k, ChanKey::Digital(_))).collect::<Vec<_>>(), before.iter().copied().filter(|k| matches!(k, ChanKey::Digital(_))).collect::<Vec<_>>(), "the discrete rows stay");
        assert!(after.iter().position(|k| matches!(k, ChanKey::Digital(_))).unwrap() >= analog.len(), "discrete rows stay after the analog ones");
    }

    #[test]
    fn moving_to_the_top_and_to_the_bottom() {
        crate::dpi::set(96);
        let mut app = demo_app();
        let analog: Vec<ChanKey> = keys(&app).into_iter().filter(|k| !matches!(k, ChanKey::Digital(_))).collect();
        let n = analog.len();
        let last = *analog.last().unwrap();
        assert!(app.active_doc_mut().unwrap().move_lanes(&[last], 0));
        assert_eq!(keys(&app)[0], last, "above the first lane");
        assert!(app.active_doc_mut().unwrap().move_lanes(&[last], n));
        let k = keys(&app);
        assert_eq!(k[n - 1], last, "below the last analog lane");
        assert_eq!(k.into_iter().filter(|k| !matches!(k, ChanKey::Digital(_))).collect::<Vec<_>>(), analog);
    }

    #[test]
    fn several_selected_lanes_move_together_keeping_their_order() {
        crate::dpi::set(96);
        let mut app = demo_app();
        let analog: Vec<ChanKey> = keys(&app).into_iter().filter(|k| !matches!(k, ChanKey::Digital(_))).collect();
        assert!(analog.len() >= 4);
        // Drag the third and the first (given out of order) to the end: they keep their order 0, 2.
        assert!(app.active_doc_mut().unwrap().move_lanes(&[analog[2], analog[0]], analog.len()));
        let got: Vec<ChanKey> = keys(&app).into_iter().filter(|k| !matches!(k, ChanKey::Digital(_))).collect();
        let mut want: Vec<ChanKey> = analog.iter().copied().enumerate().filter(|(i, _)| *i != 0 && *i != 2).map(|(_, k)| k).collect();
        want.extend([analog[0], analog[2]]);
        assert_eq!(got, want);
    }

    #[test]
    fn a_group_moves_as_one_lane() {
        crate::dpi::set(96);
        let mut app = demo_app();
        let analog: Vec<ChanKey> = keys(&app).into_iter().filter(|k| !matches!(k, ChanKey::Digital(_))).collect();
        {
            let d = app.active_doc_mut().unwrap();
            d.selection = [analog[0], analog[1]].into_iter().collect();
            d.combine_selected();
        }
        let rows = crate::lanes::lane_layout(app.active_doc().unwrap());
        let g = rows.iter().position(|r| r.members.len() == 2).expect("the group lane");
        let members = rows[g].members.clone();
        let n = rows.iter().filter(|r| !matches!(r.key, ChanKey::Digital(_))).count();
        assert!(n >= 2);
        assert!(app.active_doc_mut().unwrap().move_lanes(&[members[0]], n));
        let rows = crate::lanes::lane_layout(app.active_doc().unwrap());
        let last_analog = rows.iter().rposition(|r| !matches!(r.key, ChanKey::Digital(_))).unwrap();
        assert_eq!(rows[last_analog].members, members, "the whole group went to the end of the analog lanes");
    }

    #[test]
    fn dropping_a_lane_where_it_is_changes_nothing() {
        crate::dpi::set(96);
        let mut app = demo_app();
        let before = keys(&app);
        let first = before[0];
        let d = app.active_doc_mut().unwrap();
        assert!(!d.move_lanes(&[first], 0) && !d.move_lanes(&[first], 1));
        assert_eq!(keys(&app), before);
        assert!(app.active_doc().unwrap().chans.iter().all(|c| c.order.is_none()), "no place was written");
    }

    #[test]
    fn an_undo_does_not_take_back_view_only_drags() {
        crate::dpi::set(96);
        let mut app = demo_app();
        let analog: Vec<ChanKey> = keys(&app).into_iter().filter(|k| !matches!(k, ChanKey::Digital(_))).collect();
        app.snapshot_undo();
        {
            let d = app.active_doc_mut().unwrap();
            d.selection = [analog[0], analog[1]].into_iter().collect();
            assert!(d.combine_selected());
            d.selection.clear();
        }
        let moved_key = *analog.last().unwrap();
        {
            let d = app.active_doc_mut().unwrap();
            assert!(d.move_lanes(&[moved_key], 0));
            d.set_lane_heights(&[vec![analog[2]]], 150.0);
        }
        let (ranks, heights) = (app.active_doc().unwrap().chans.iter().map(|c| c.order).collect::<Vec<_>>(), (app.active_doc().unwrap().height_factor(analog[2]), app.active_doc().unwrap().height_factor(moved_key)));
        app.dispatch(Command::Undo);
        let d = app.active_doc().unwrap();
        assert!(d.chans[0].group.is_none() && d.chans[1].group.is_none(), "the combine was undone");
        assert_eq!(d.chans.iter().map(|c| c.order).collect::<Vec<_>>(), ranks, "the places stay");
        assert_eq!(keys(&app)[0], moved_key, "the moved lane is still first (the ungrouped lane shows again)");
        assert_eq!((d.height_factor(analog[2]), d.height_factor(moved_key)), heights, "the heights stay");
    }
}
