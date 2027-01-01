//! Resizing and reordering the channel area with the mouse (design §3.1, the maintainer's decisions of 2026-12-11).
//!
//! - **Lane height**: a press on an analog lane's bottom border (a few `zs` pixels, in the header and in the plot) and
//!   a drag change the lane's height factor live; with several lanes selected and the dragged one among them every
//!   selected lane takes the same height; a group is one lane; a double click on the border gives the default height
//!   back.
//! - **Panel width**: a press on the panel's right edge and a drag change `View/PanelWidth` (100 % units, the document's own) for all
//!   lanes; a double click gives the automatic width back.
//! - **Lane order**: the rows dragged by the header (as to combine channels) and dropped near a row's border move there,
//!   any row to any border; the insertion line shows where. Analog-kind lanes alone dropped on another's middle are
//!   combined with it; with a discrete channel among them, or for added time axes alone, the nearest border takes the drop.
//! - **Two forms of the order** ([`Doc::row_order`]): while the discrete rows stand after all the analog-kind lanes in the
//!   record's order, only the analog-kind lanes have place numbers (`LaneOrder`, saved in `.set`; none in a record whose
//!   lanes nobody has moved), and an added time axis among the discrete rows stands before one of them. Once a discrete
//!   row stands elsewhere the view is mixed ([`Doc::mixed`]): every row has a place number in the one order. A move that
//!   gives the first form back takes the discrete rows' numbers away.
//! - **Undo** (#394): each finished height drag, double-click reset, lane move, change of the display limits (#533) and
//!   vertical zoom step (on the selected lanes, or with none selected on the document's height), and each finished panel-width drag or reset, is one step
//!   of the document's undo history ([`ViewStep`]). So are the other changes of the rows that leave the record as it is:
//!   combining and separating channels (#556), hiding them and showing them again (#655), the colours and the formats of
//!   their names, the added time axes; and a channel's other name ([`crate::setfile::NameStep`]). Such a
//!   step holds only what it changed, so that its undo leaves alone what was made since (#638).
//!
//! The geometry is plain functions of the lane rectangles so that the painting, the hit tests and the tests read the
//! same numbers; every length is the design's at 100 %, taken through `dpi::zs`.

use crate::app::{ChanKey, ChanView, Computed, DigFlags, Doc, HVizir, NameStyle, StatRows, ValueMode};
use crate::timeaxis::{AxisPlace, TimeAxis};
use crate::oscgeom::Window;
use crate::lanecmd::{HideMemo, LANE_H_MAX, LANE_H_MIN};
use crate::lanes::Row;
use eframe::egui::{Color32, Pos2};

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
    pub before: Box<LaneViewState>,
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
    /// Between rows: the dragged ones are inserted before row `slot` (`rows.len()`: after the last one).
    Between(usize),
}

/// The drop zone at height `y` for a drag of analog-kind lanes: near a row's border an insertion; on a lane's middle a
/// combine; on a discrete row, which is combined with nothing, an insertion at its nearer border; below the rows nothing.
pub fn drop_zone(doc: &Doc, rows: &[Row], tops: &[f32], y: f32) -> Option<DropZone> {
    let near = nearest_border(rows, tops, y)?;
    if (insertion_y(rows, tops, near) - y).abs() < crate::dpi::zs(INSERT_REACH) {
        return Some(DropZone::Between(near));
    }
    let li = rows.iter().zip(tops).position(|(r, &t)| y >= t && y < t + r.h)?;
    Some(if crate::lanes::is_discrete(doc, &rows[li]) { DropZone::Between(near) } else { DropZone::Lane(li) })
}

/// The slot of the row border nearest to height `y` (the upper one on a tie): where rows that are combined with nothing
/// land, a drag with a discrete channel in it or of added time axes alone.
pub fn nearest_border(rows: &[Row], tops: &[f32], y: f32) -> Option<usize> {
    let far = |s: &usize| (insertion_y(rows, tops, *s) - y).abs();
    (0..=rows.len()).min_by(|a, b| far(a).total_cmp(&far(b))).filter(|_| !rows.is_empty())
}

/// The y of the insertion line for `slot`.
pub fn insertion_y(rows: &[Row], tops: &[f32], slot: usize) -> f32 {
    if slot < rows.len() { tops[slot] } else { tops.last().copied().unwrap_or(0.0) + rows.last().map_or(0.0, |r| r.h) }
}

/// The colours of a channel and the format of its name.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Look {
    /// A discrete channel has none until it is given one.
    color: Option<Color32>,
    custom: bool,
    name_color: Option<Color32>,
    name_style: NameStyle,
}

/// How a channel is shown by the commands that are no steps of the history.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
struct Shown {
    invert: bool,
    remove_dc: bool,
    adc_counts: bool,
    stats: StatRows,
    /// On the frequency, the vector and the circle diagram.
    on: [bool; 3],
    primary: bool,
}

/// What a [`LaneViewState`] holds of one lane; a value that is `None` is one the state does not touch.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
struct LaneView {
    height: Option<Option<f32>>,
    order: Option<Option<i32>>,
    /// The display limits, as [`crate::app::ChanView::window`] keeps them.
    window: Option<Option<Window>>,
    /// The combined lane the channel is in.
    group: Option<Option<u32>>,
    mode: Option<ValueMode>,
    look: Option<Look>,
    visible: Option<bool>,
    /// No step holds these.
    shown: Option<Shown>,
}

impl LaneView {
    fn of_chan(c: &ChanView) -> LaneView {
        LaneView {
            height: Some(c.height),
            order: Some(c.order),
            window: Some(c.window),
            group: Some(c.group),
            mode: Some(c.mode),
            look: Some(Look { color: Some(c.color), custom: c.custom_color, name_color: c.name_color, name_style: c.name_style }),
            visible: Some(c.visible),
            shown: Some(Shown { invert: c.invert, remove_dc: c.remove_dc, adc_counts: c.adc_counts, stats: c.stats, on: [c.on_freq, c.on_vector, c.on_circle], primary: c.primary }),
        }
    }

    fn of_computed(c: &Computed) -> LaneView {
        LaneView {
            height: Some(c.height),
            order: Some(c.order),
            window: Some(c.window),
            group: Some(c.group),
            mode: Some(c.mode),
            look: Some(Look { color: Some(c.color), custom: c.custom_color, name_color: c.name_color, name_style: c.name_style }),
            visible: Some(c.visible),
            shown: Some(Shown { invert: c.invert, remove_dc: c.remove_dc, adc_counts: c.adc_counts, stats: c.stats, on: [c.on_freq, c.on_vector, c.on_circle], primary: false }),
        }
    }

    fn of_digital(visible: bool, f: &DigFlags) -> LaneView {
        LaneView {
            order: Some(f.order),
            mode: Some(f.mode),
            look: Some(Look { color: f.color, custom: false, name_color: f.name_color, name_style: f.name_style }),
            visible: Some(visible),
            shown: Some(Shown { invert: f.invert, remove_dc: f.remove_dc, ..Shown::default() }),
            ..LaneView::default()
        }
    }

    fn only_place(self) -> LaneView {
        LaneView { order: self.order, ..LaneView::default() }
    }

    fn without_place(self) -> LaneView {
        LaneView { order: None, ..self }
    }

    /// The values that `other` has different and a step holds; `None` when there are none.
    fn unlike(&self, other: &LaneView) -> Option<LaneView> {
        let v = LaneView {
            height: self.height.filter(|_| self.height != other.height),
            order: self.order.filter(|_| self.order != other.order),
            window: self.window.filter(|_| self.window != other.window),
            group: self.group.filter(|_| self.group != other.group),
            mode: self.mode.filter(|_| self.mode != other.mode),
            look: self.look.filter(|_| self.look != other.look),
            visible: self.visible.filter(|_| self.visible != other.visible),
            shown: None,
        };
        (v != LaneView::default()).then_some(v)
    }

    fn put_chan(&self, c: &mut ChanView) {
        c.height = self.height.unwrap_or(c.height);
        c.order = self.order.unwrap_or(c.order);
        c.window = self.window.unwrap_or(c.window);
        c.group = self.group.unwrap_or(c.group);
        c.mode = self.mode.unwrap_or(c.mode);
        c.visible = self.visible.unwrap_or(c.visible);
        if let Some(l) = self.look {
            (c.color, c.custom_color, c.name_color, c.name_style) = (l.color.unwrap_or(c.color), l.custom, l.name_color, l.name_style);
        }
        if let Some(s) = self.shown {
            (c.invert, c.remove_dc, c.adc_counts, c.stats, c.primary) = (s.invert, s.remove_dc, s.adc_counts, s.stats, s.primary);
            [c.on_freq, c.on_vector, c.on_circle] = s.on;
        }
    }

    fn put_computed(&self, c: &mut Computed) {
        c.height = self.height.unwrap_or(c.height);
        c.order = self.order.unwrap_or(c.order);
        c.window = self.window.unwrap_or(c.window);
        c.group = self.group.unwrap_or(c.group);
        c.mode = self.mode.unwrap_or(c.mode);
        c.visible = self.visible.unwrap_or(c.visible);
        if let Some(l) = self.look {
            (c.color, c.custom_color, c.name_color, c.name_style) = (l.color.unwrap_or(c.color), l.custom, l.name_color, l.name_style);
        }
        if let Some(s) = self.shown {
            (c.invert, c.remove_dc, c.adc_counts, c.stats) = (s.invert, s.remove_dc, s.adc_counts, s.stats);
            [c.on_freq, c.on_vector, c.on_circle] = s.on;
        }
    }

    fn put_digital(&self, visible: &mut bool, f: &mut DigFlags) {
        f.order = self.order.unwrap_or(f.order);
        f.mode = self.mode.unwrap_or(f.mode);
        *visible = self.visible.unwrap_or(*visible);
        if let Some(l) = self.look {
            (f.color, f.name_color, f.name_style) = (l.color, l.name_color, l.name_style);
        }
        if let Some(s) = self.shown {
            (f.invert, f.remove_dc) = (s.invert, s.remove_dc);
        }
    }
}

/// What one side of a lane step does with a horizontal visor, which separating channels takes off them.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Level {
    /// It comes back, while it is on no channel. A computed channel by its [`Computed::seq`].
    Back(HVizir, Option<u64>),
    /// It goes from this channel.
    Off(ChanKey, Option<u64>),
}

/// The lanes' heights, places and display limits, which channels are combined, and how each is shown (see
/// [`Doc::lane_view_state`]): what an undo of a record step leaves alone, and, cut down to what a change touched, both
/// sides of a lane step ([`ViewStep::Lanes`]).
#[derive(Debug, Clone, PartialEq)]
pub struct LaneViewState {
    /// The file channels' ids, by which the state finds its channels again after a merge.
    ids: Vec<String>,
    /// Each file channel's; `None`: the state does not touch the channel.
    chans: Vec<Option<LaneView>>,
    /// The formula channels', by `Computed::seq`. Formula channels are added, deleted and renamed outside the history, so
    /// a place in the list, or a name, may be another formula's by the time a step is undone; a number never is.
    computed: Vec<(u64, LaneView)>,
    /// The added time axes' places, by id.
    axes: Vec<(u32, AxisPlace)>,
    /// The axes themselves: in a step only when it changed more of them than their places, and put in only by one.
    list: Option<Vec<TimeAxis>>,
    /// The horizontal visors as they are; in a step [`LaneViewState::levels`] instead.
    hviz: [(HVizir, Option<u64>); 2],
    levels: [Option<Level>; 2],
    /// The discrete channels' names in the file ([`Doc::file_key`]), which a rename leaves, by which they, and an axis among
    /// them, find their places again after a merge.
    digital: Vec<String>,
    /// The discrete channels' places, as `chans`.
    digs: Vec<Option<LaneView>>,
    /// What the hide buttons know, with the computed channels' [`Computed::seq`] then; in a step only when it changed that.
    hid: Option<(HideMemo, Vec<u64>)>,
}

impl LaneViewState {
    /// The analog channels whose automatic colour would be another one from now on have the colour `kept` says as their own.
    pub(crate) fn keep_colours(&mut self, kept: &[Option<Color32>]) {
        if self.chans.len() != kept.len() {
            return;
        }
        for (v, colour) in self.chans.iter_mut().zip(kept) {
            let look = v.as_mut().and_then(|v| v.look.as_mut()).filter(|l| !l.custom);
            if let (Some(l), Some(_)) = (look, colour) {
                (l.color, l.custom) = (*colour, true);
            }
        }
    }

    fn each(&mut self, f: impl Fn(LaneView) -> LaneView) {
        for v in self.chans.iter_mut().chain(&mut self.digs).flatten().chain(self.computed.iter_mut().map(|c| &mut c.1)) {
            *v = f(*v);
        }
    }

    /// The state's places alone, for a deletion, whose undo gives them back and leaves the rest.
    pub(crate) fn only_places(mut self) -> LaneViewState {
        self.each(LaneView::only_place);
        self.list = None;
        self
    }

    /// Without the formula channels that are not among `these` ([`Computed::seq`]).
    pub(crate) fn forget_formulas(&mut self, d: &Doc, these: &std::collections::BTreeSet<u64>) {
        let formula = |seq: u64| d.computed.iter().any(|c| c.seq == seq && crate::setfile::is_formula(c));
        self.computed.retain(|c| these.contains(&c.0) || !formula(c.0));
    }

    /// The view of `k`, a channel the state knows by this key.
    fn view_mut(&mut self, k: ChanKey) -> Option<&mut LaneView> {
        match k {
            ChanKey::Analog(i) => self.chans.get_mut(i)?.as_mut(),
            ChanKey::Digital(i) => self.digs.get_mut(i)?.as_mut(),
            ChanKey::Computed(j) => self.computed.get_mut(j).map(|c| &mut c.1),
            ChanKey::Axis(_) => None,
        }
    }

    fn of_computed(&self, c: &crate::app::Computed) -> Option<&LaneView> {
        self.computed.iter().find(|v| v.0 == c.seq).map(|v| &v.1)
    }

    /// Whether it has places to give.
    fn has_places(&self) -> bool {
        !self.axes.is_empty() || self.chans.iter().chain(&self.digs).flatten().chain(self.computed.iter().map(|c| &c.1)).any(|v| v.order.is_some())
    }

    /// Whether any row has another place in `other`, a state of the same channels; an added or a deleted axis makes it so.
    fn placed_unlike(&self, other: &LaneViewState) -> bool {
        let orders = |s: &LaneViewState| -> Vec<_> { s.chans.iter().chain(&s.digs).map(|v| v.and_then(|v| v.order)).collect() };
        let computed = |s: &LaneViewState| -> Vec<_> { s.computed.iter().map(|c| (c.0, c.1.order)).collect() };
        orders(self) != orders(other) || computed(self) != computed(other) || self.axes != other.axes
    }
}

/// A finished change of the view that is one undo step (#394): a lane-height drag or reset (every lane it acted on
/// together), a lane move, a vertical zoom step on the selected lanes, a change of the display limits (#533), channels combined
/// or separated (#556), hidden or shown again (#655), their colours and the format of their names, an added time axis and what is done with it; a vertical zoom step with no lane selected; a
/// panel-width drag or reset. It holds only what the change touched, as it was before and after, so undoing it leaves
/// alone every other lane and every change made outside the history. The places are one thing, a number for each row in one
/// count: a step that changed any holds all of them, as what comes in between may count the rows anew.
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
    /// A channel's other name (#655).
    Name(Box<crate::setfile::NameStep>),
}

impl ViewStep {
    /// The lane step from `before` to `after` (both of the same document, taken around one change), cut down to what
    /// changed; `None` when nothing did.
    pub(crate) fn lanes(before: LaneViewState, after: LaneViewState) -> Option<ViewStep> {
        // (A press that begins a drag may end a rename, a step before this one.)
        if before.ids.len() != after.ids.len() || before.chans.len() != after.chans.len() {
            return None;
        }
        let placed = before.placed_unlike(&after);
        let unlike = |c: &LaneView, o: &LaneView| match c.unlike(o).map(|v| LaneView { mode: if v.group.is_some() { c.mode } else { v.mode }, ..v }) {
            v if !placed => v,
            v => Some(LaneView { order: c.order, ..v.unwrap_or_default() }),
        };
        let all = |s: &[Option<LaneView>], other: &[Option<LaneView>]| -> Vec<Option<LaneView>> { s.iter().zip(other).map(|(c, o)| unlike(c.as_ref()?, o.as_ref()?)).collect() };
        let what = |s: &LaneViewState| s.list.iter().flatten().map(|a| TimeAxis { place: AxisPlace::Analog(None), ..a.clone() }).collect::<Vec<_>>();
        let listed = what(&before) != what(&after);
        let taken = [0, 1].map(|n| Some(before.hviz[n]).filter(|(h, _)| h.chan.is_some() && after.hviz[n].0.chan.is_none()));
        let cut = |s: &LaneViewState, other: &LaneViewState| LaneViewState {
            ids: after.ids.clone(),
            chans: all(&s.chans, &other.chans),
            computed: s.computed.iter().filter_map(|(seq, c)| Some((*seq, unlike(c, &other.computed.iter().find(|o| o.0 == *seq)?.1)?))).collect(),
            axes: s.axes.iter().filter(|_| placed).copied().collect(),
            list: s.list.clone().filter(|_| listed),
            hviz: Default::default(),
            levels: [None; 2],
            digital: s.digital.clone(),
            digs: all(&s.digs, &other.digs),
            hid: s.hid.clone().filter(|h| other.hid.as_ref().is_some_and(|o| o.0 != h.0)),
        };
        let (mut b, mut a) = (cut(&before, &after), cut(&after, &before));
        b.levels = taken.map(|t| t.map(|(h, seq)| Level::Back(h, seq)));
        a.levels = taken.map(|t| t.and_then(|(h, seq)| Some(Level::Off(h.chan?, seq))));
        (placed || listed || a.chans.iter().chain(&a.digs).any(Option::is_some) || !a.computed.is_empty()).then_some(ViewStep::Lanes { before: Box::new(b), after: Box::new(a) })
    }

    /// The step of the channels' colours and their names' formats alone, whatever else changed from `before` to `after`.
    pub(crate) fn looks(mut before: LaneViewState, mut after: LaneViewState) -> Option<ViewStep> {
        for s in [&mut before, &mut after] {
            s.each(|v| LaneView { look: v.look, ..LaneView::default() });
            (s.list, s.hviz, s.hid) = (None, Default::default(), None);
        }
        ViewStep::lanes(before, after)
    }

    /// Whether it changed no more than the heights, the places and the limits, or the whole view's sizes.
    pub(crate) fn of_lanes_only(&self) -> bool {
        let ViewStep::Lanes { after: s, .. } = self else { return !matches!(self, ViewStep::Name(_)) };
        let more = |v: &LaneView| v.group.is_some() || v.mode.is_some() || v.look.is_some() || v.visible.is_some();
        s.list.is_none() && s.levels == [None; 2] && !s.chans.iter().chain(&s.digs).flatten().chain(s.computed.iter().map(|c| &c.1)).any(more)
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

/// For each channel of `now` its number in `was`; `None` when that cannot be told.
fn places(now: &[String], was: &[String]) -> Option<Vec<Option<usize>>> {
    if now.len() == was.len() {
        return Some((0..now.len()).map(Some).collect());
    }
    let at = |v: &[String]| -> std::collections::HashMap<String, usize> { v.iter().enumerate().map(|(k, id)| (id.clone(), k)).collect() };
    let (of_was, of_now) = (at(was), at(now));
    (of_was.len() == was.len() && of_now.len() == now.len()).then(|| now.iter().map(|id| of_was.get(id).copied()).collect())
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
    #[cfg(test)]
    pub(crate) fn lane_orders(&self) -> Vec<Option<i32>> {
        self.chans.iter().map(|c| c.order).chain(self.computed.iter().map(|c| c.order)).chain(self.digital_orders()).collect()
    }

    fn digital_orders(&self) -> impl Iterator<Item = Option<i32>> + '_ {
        (0..self.osc.digital.len()).map(|i| self.dig(i).order)
    }

    /// Whether the rows are mixed: the discrete ones have places of their own.
    pub(crate) fn mixed(&self) -> bool {
        self.digital_orders().any(|o| o.is_some())
    }

    fn lane_order_of(&self, k: ChanKey) -> Option<i32> {
        match k {
            ChanKey::Analog(i) => self.chans.get(i)?.order,
            ChanKey::Computed(j) => self.computed.get(j)?.order,
            ChanKey::Digital(i) => self.dig(i).order,
            ChanKey::Axis(id) => match self.axis(id)?.place {
                AxisPlace::Analog(order) => order,
                AxisPlace::Discrete { .. } => None,
            },
        }
    }

    fn pending_lane(&self, k: ChanKey) -> bool {
        matches!(k, ChanKey::Computed(j) if self.computed.get(j).is_none_or(|c| c.formula == crate::merge_ui::PENDING))
    }

    /// Whether `k` is a discrete channel, of the record or pasted.
    fn discrete_lane(&self, k: ChanKey) -> bool {
        match k {
            ChanKey::Digital(_) => true,
            ChanKey::Computed(j) => self.pending_digital(j),
            ChanKey::Analog(_) | ChanKey::Axis(_) => false,
        }
    }

    /// Whether `k` is an analog-kind channel: of the record, a computed or a pasted one.
    fn analog_lane(&self, k: ChanKey) -> bool {
        k.is_channel() && !self.discrete_lane(k)
    }

    /// Every row of the view from top to bottom, hidden and pasted ones too.
    ///
    /// Not mixed: the analog-kind lanes and the axes among them ([`Doc::analog_part`]), then the discrete rows in the
    /// record's order, each below the axes and the pasted rows that stand before it.
    ///
    /// Mixed: by the place numbers. A row without one (made since the last move) comes after the last analog-kind lane when
    /// it is one of these, else at the end; a pasted one above the channel it will be merged before.
    pub fn row_order(&self) -> Vec<ChanKey> {
        let nd = self.osc.digital.len();
        // The pasted discrete rows, each with the discrete channel it stands before (`nd`: at the end).
        let pasted: Vec<(usize, ChanKey)> = (0..self.computed.len())
            .filter(|&j| self.pending_digital(j))
            .map(|j| (if let Some(ChanKey::Digital(i)) = self.computed[j].before { i.min(nd) } else { nd }, ChanKey::Computed(j)))
            .collect();
        if !self.mixed() {
            let mut list = self.analog_part();
            for i in 0..=nd {
                list.extend(self.axes_before(i).into_iter().map(ChanKey::Axis));
                list.extend(pasted.iter().filter(|p| p.0 == i).map(|p| p.1));
                list.extend((i < nd).then_some(ChanKey::Digital(i)));
            }
            return list;
        }
        let kind0 = self.kind0_order();
        let own = kind0.iter().copied().filter(|&k| !self.pending_lane(k)).chain((0..nd).map(ChanKey::Digital)).chain(self.analog_axes());
        let (mut list, loose): (Vec<ChanKey>, Vec<ChanKey>) = own.partition(|&k| self.lane_order_of(k).is_some());
        list.sort_by_key(|&k| self.lane_order_of(k));
        let (lanes, others): (Vec<ChanKey>, Vec<ChanKey>) = loose.into_iter().partition(|&k| self.analog_lane(k));
        let at = self.end_of_lanes(&list);
        list.splice(at..at, lanes);
        list.extend(others);
        let before = |list: &[ChanKey], i: usize| list.iter().position(|&k| k == ChanKey::Digital(i)).unwrap_or(list.len());
        // An axis with a place of the other form (added since the last move).
        if self.axes.iter().any(|a| matches!(a.place, AxisPlace::Discrete { .. })) {
            for i in 0..=nd {
                let at = before(&list, i);
                list.splice(at..at, self.axes_before(i).into_iter().map(ChanKey::Axis));
            }
        }
        self.place_pasted(&kind0, &mut list);
        for (i, k) in pasted {
            list.insert(before(&list, i), k);
        }
        list
    }

    /// The place in `list` after its last analog-kind lane; without one its top.
    fn end_of_lanes(&self, list: &[ChanKey]) -> usize {
        list.iter().rposition(|&k| self.analog_lane(k)).map_or(0, |t| t + 1)
    }

    /// The upper part of a view that is not mixed from top to bottom, hidden lanes too: the analog-kind channels and the
    /// added time axes among them.
    pub fn analog_part(&self) -> Vec<ChanKey> {
        let mut list = self.kind0_order();
        list.extend(self.analog_axes());
        self.apply_lane_order(list)
    }

    /// The record's analog-kind order (`list`, [`Doc::kind0_order`]) with the places the mouse gave: the channels that
    /// have one sorted by it, the ones without after them in the record's order, the pasted ones as [`Doc::place_pasted`]
    /// has them. Without any place the list stands.
    fn apply_lane_order(&self, list: Vec<ChanKey>) -> Vec<ChanKey> {
        if !list.iter().any(|&k| !self.pending_lane(k) && self.lane_order_of(k).is_some()) {
            return list;
        }
        let mut placed: Vec<ChanKey> = list.iter().copied().filter(|&k| !self.pending_lane(k)).collect();
        placed.sort_by_key(|&k| self.lane_order_of(k).unwrap_or(i32::MAX));
        self.place_pasted(&list, &mut placed);
        placed
    }

    /// Puts the pasted analog lanes of `natural` ([`Doc::kind0_order`]) into `placed`, the rows that have places: each with
    /// as many analog-kind channels above it as in `natural` (added axes and discrete rows do not count), but right before
    /// the channel it will be merged before, wherever that went.
    fn place_pasted(&self, natural: &[ChanKey], placed: &mut Vec<ChanKey>) {
        let mixed = self.mixed();
        let channel = |k: &ChanKey| self.analog_lane(*k) && !self.pending_lane(*k);
        for (t, &p) in natural.iter().enumerate().filter(|(_, k)| self.pending_lane(**k)) {
            let above = natural[..t].iter().filter(|k| channel(k)).count();
            let end = if mixed { self.end_of_lanes(placed) } else { placed.len() };
            let at = placed.iter().enumerate().filter(|(_, k)| channel(k)).nth(above).map_or(end, |(at, _)| at);
            placed.insert(at, p);
        }
        let pasted: Vec<ChanKey> = placed.iter().copied().filter(|&k| self.pending_lane(k)).collect();
        for p in pasted {
            let before = if let ChanKey::Computed(j) = p { self.computed.get(j).and_then(|c| c.before) } else { None };
            if let Some(anchor) = before.filter(|a| placed.contains(a) && !self.pending_lane(*a)) {
                placed.retain(|&k| k != p);
                let at = placed.iter().position(|&k| k == anchor).unwrap_or(placed.len());
                placed.insert(at, p);
            }
        }
    }

    /// The rows whose order the place numbers give, pasted ones too: all of a mixed view, else its upper part.
    pub(crate) fn numbered_rows(&self) -> Vec<ChanKey> {
        if self.mixed() { self.row_order() } else { self.analog_part() }
    }

    /// [`Doc::numbered_rows`], when they have places at all.
    pub(crate) fn placed_lanes(&self) -> Option<Vec<ChanKey>> {
        let list = self.numbered_rows();
        list.iter().any(|&k| self.lane_order_of(k).is_some()).then_some(list)
    }

    /// The numbered rows go in the order `list`: each gets its place in it, unless it is that order anyway. In a mixed view
    /// one without a number gets it all the same: a channel made later comes by the numbers.
    pub(crate) fn keep_lane_order(&mut self, list: &[ChanKey]) {
        let missing = self.mixed() && list.iter().any(|&k| !self.pending_lane(k) && self.lane_order_of(k).is_none());
        if missing || self.numbered_rows() != list {
            self.set_ranks(list);
        }
    }

    fn set_ranks(&mut self, list: &[ChanKey]) {
        let ranked: Vec<(usize, ChanKey)> = list.iter().copied().enumerate().filter(|(_, k)| !self.pending_lane(*k)).collect();
        for (t, k) in ranked {
            let place = Some(t as i32);
            match k {
                ChanKey::Analog(i) => self.chans[i].order = place,
                ChanKey::Computed(j) => self.computed[j].order = place,
                ChanKey::Digital(i) => self.dig_mut(i).order = place,
                ChanKey::Axis(id) => {
                    if let Some(a) = self.axis_mut(id) {
                        a.place = AxisPlace::Analog(place);
                    }
                }
            }
        }
    }

    /// The whole view goes in the order `list` (the rows of [`Doc::row_order`]), in which `moved` have just been moved.
    fn set_row_order(&mut self, list: &[ChanKey], moved: &[ChanKey]) {
        let first = list.iter().position(|&k| self.discrete_lane(k)).unwrap_or(list.len());
        let digital: Vec<usize> = list.iter().filter_map(|k| if let ChanKey::Digital(i) = k { Some(*i) } else { None }).collect();
        if !digital.is_sorted() || list[first..].iter().any(|&k| self.analog_lane(k) && !self.pending_lane(k)) {
            return self.set_ranks(list);
        }
        // The discrete rows are the last ones, in the record's order: they need no numbers. An axis above the first of them
        // is one of the lanes', unless it stood before that row already and has not been moved.
        let before_a_row = |k: ChanKey| matches!(k, ChanKey::Axis(id) if !moved.contains(&k) && self.axis(id).is_some_and(|a| matches!(a.place, AxisPlace::Discrete { .. })));
        let of_lanes = |k: ChanKey| if k.is_channel() { !self.pending_lane(k) } else { !moved.contains(&k) && !before_a_row(k) };
        let above = list[..first].iter().rposition(|&k| of_lanes(k)).map_or(0, |t| t + 1);
        let (upper, lower) = list.split_at(list[above..first].iter().position(|&k| before_a_row(k)).map_or(first, |t| above + t));
        for i in 0..self.osc.digital.len() {
            if self.dig(i).order.is_some() {
                self.dig_mut(i).order = None;
            }
        }
        let mut axes = Vec::new();
        for &k in lower {
            match k {
                ChanKey::Axis(id) => axes.push(id),
                ChanKey::Digital(i) => self.put_axes_before(i, &std::mem::take(&mut axes)),
                ChanKey::Analog(_) | ChanKey::Computed(_) => {}
            }
        }
        self.put_axes_before(self.osc.digital.len(), &axes);
        let own = |v: &[ChanKey]| v.iter().copied().filter(|&k| !self.pending_lane(k)).collect::<Vec<_>>();
        if own(&self.analog_part()) != own(upper) {
            self.set_ranks(upper);
        }
    }

    /// Moves the rows of `keys` (each lane with its group) before row `slot` of the lane layout ([`DropZone::Between`]), in
    /// the order they stand in. A pasted row that waits is not moved: it stands by the channel it will be merged before.
    /// Returns whether the order changed.
    pub fn move_lanes(&mut self, keys: &[ChanKey], slot: usize) -> bool {
        let rows = crate::lanes::lane_layout(self);
        let (block, rest): (Vec<usize>, Vec<usize>) = (0..rows.len()).filter(|&t| !self.pending_lane(rows[t].key)).partition(|&t| keys.iter().any(|&k| rows[t].has(k)));
        let (upper, lower) = rest.split_at(rest.iter().filter(|&&t| t < slot).count());
        if block.is_empty() || upper.iter().chain(&block).chain(lower).is_sorted() {
            return false;
        }
        // Every row, a combined lane's channels together where the lane is drawn, its hidden ones too.
        let row_of = |k: ChanKey| rows.iter().position(|r| r.key == k || self.group_of(k).is_some_and(|g| self.group_of(r.key) == Some(g)));
        let list = self.row_order();
        let mut full: Vec<ChanKey> = Vec::with_capacity(list.len());
        for &k in &list {
            match row_of(k).filter(|_| self.group_of(k).is_some()) {
                Some(t) if rows[t].key == k => full.extend(list.iter().filter(|&&m| self.group_of(m) == self.group_of(k))),
                Some(_) => {}
                None => full.push(k),
            }
        }
        let (moved, mut next): (Vec<ChanKey>, Vec<ChanKey>) = full.into_iter().partition(|&k| row_of(k).is_some_and(|t| block.contains(&t)));
        // There may be hidden rows between the two the block comes between. Discrete rows come below them, analog-kind lanes
        // above, so that hidden discrete rows under the lanes stay under them; an axis goes with the channel above it.
        let place = |t: Option<&usize>| t.and_then(|&t| next.iter().position(|&k| k == rows[t].key));
        let kind = Some(rows[block[0]].key).filter(|k| k.is_channel()).or_else(|| upper.iter().rev().map(|&t| rows[t].key).find(|k| k.is_channel()));
        let to = if kind.is_some_and(|k| self.discrete_lane(k)) {
            place(lower.first()).unwrap_or(next.len())
        } else {
            // (Below all the channels of a combined lane.)
            place(upper.last()).map_or(0, |at| {
                let group = self.group_of(next[at]);
                at + 1 + next[at + 1..].iter().take_while(|&&k| group.is_some() && self.group_of(k) == group).count()
            })
        };
        next.splice(to..to, moved.iter().copied());
        self.set_row_order(&next, &moved);
        true
    }

    /// The number of a computed channel about to be made in a mixed view: the last analog-kind lane's, below which it comes
    /// (of rows with one number the older channel is first), and by which it stands there when that lane goes.
    pub(crate) fn new_lane_number(&self) -> Option<i32> {
        self.mixed().then(|| self.row_order().into_iter().rev().find_map(|k| self.lane_order_of(k).filter(|_| self.analog_lane(k)))).flatten()
    }

    /// Runs `change` as one lane step of the history, if it changes anything such a step holds.
    pub(crate) fn lane_step(&mut self, change: impl FnOnce(&mut Doc)) {
        let before = self.lane_view_state();
        change(self);
        let step = ViewStep::lanes(before, self.lane_view_state());
        self.push_view_step(step);
    }

    /// Pushes a finished change of the view, clearing the redo history; `None` (nothing changed) pushes nothing.
    pub(crate) fn push_view_step(&mut self, step: Option<ViewStep>) {
        if let Some(step) = step {
            self.undo.push(crate::app::UndoStep::View(step));
            self.redo.clear();
        }
    }

    /// The side `s` of a lane step goes in ([`Doc::put_lane_view_state`]), and `left`, the other one, is left. A computed
    /// channel made since does not know the count of its places: it comes where a new one does.
    pub(crate) fn put_lane_step(&mut self, s: &mut LaneViewState, left: &mut LaneViewState) {
        // A computed channel made since stands where it is when the way goes back to the side left.
        if left.has_places() {
            for c in self.computed.iter().filter(|c| c.formula != crate::merge_ui::PENDING) {
                if left.of_computed(c).is_none() {
                    left.computed.push((c.seq, LaneView { order: Some(c.order), ..LaneView::default() }));
                }
            }
        }
        if let Some(list) = &s.list {
            self.axes.clone_from(list);
            let gone: Vec<ChanKey> = self.selection.iter().copied().chain(self.sel_anchor).filter(|k| matches!(k, ChanKey::Axis(id) if self.axis(*id).is_none_or(|a| !a.visible))).collect();
            gone.into_iter().for_each(|k| self.deselect(k));
        }
        let mut others = s.clone();
        others.each(|v| LaneView { mode: None, ..v });
        self.put_lane_view_state(&others);
        self.put_modes(s, left);
        self.put_hidden(s);
        for (n, level) in s.levels.iter().enumerate() {
            let key = |k: ChanKey, seq: Option<u64>| match (k, seq) {
                (_, Some(seq)) => self.computed.iter().position(|c| c.seq == seq).map(ChanKey::Computed),
                _ => Some(k),
            };
            match *level {
                Some(Level::Back(h, seq)) if self.hviz[n].chan.is_none() => {
                    if let Some(k) = h.chan.and_then(|k| key(k, seq)) {
                        self.hviz[n] = HVizir { chan: Some(k), ..h };
                    }
                }
                Some(Level::Off(k, seq)) if self.hviz[n].chan.is_some() && self.hviz[n].chan == key(k, seq) => self.hviz[n] = HVizir::default(),
                _ => {}
            }
        }
        self.put_places_of_new(s);
    }

    /// What the side `s` of a step, whose values are in, hides is not selected any more, and the hide buttons know what they
    /// knew on that side.
    fn put_hidden(&mut self, s: &LaneViewState) {
        if s.chans.iter().chain(&s.digs).flatten().chain(s.computed.iter().map(|c| &c.1)).any(|v| v.visible.is_some()) {
            self.deselect_hidden();
            // (The change watch leaves it out.)
            self.set.modified = true;
        }
        if let Some((memo, seqs)) = &s.hid {
            self.hide_memo = memo.moved(&|k| match k {
                ChanKey::Computed(j) => self.computed.iter().position(|c| Some(&c.seq) == seqs.get(j)).map(ChanKey::Computed),
                k => Some(k),
            });
        }
    }

    /// The rows that are not shown leave the selection.
    pub(crate) fn deselect_hidden(&mut self) {
        let hidden: Vec<ChanKey> = self.selection.iter().copied().chain(self.sel_anchor).filter(|&k| !self.lane_visible(k)).collect();
        hidden.into_iter().for_each(|k| self.deselect(k));
    }

    /// The places from before a deletion go back in.
    pub(crate) fn put_places(&mut self, s: &LaneViewState) {
        self.put_lane_view_state(s);
        self.put_places_of_new(s);
    }

    /// The value modes of the side `s` go in, a lane's together: where its channels have the modes of `left` still. One
    /// chosen since, which is no step, stays, unless channels of two modes would be in one combined lane. Both sides then say what
    /// is left and what is there, so that the way back gives the same again.
    fn put_modes(&mut self, s: &mut LaneViewState, left: &mut LaneViewState) {
        // (A step that holds modes is undone in the record it was made in: a merge after it keeps that one.)
        if (s.chans.len(), s.digs.len()) != (self.chans.len(), self.osc.digital.len()) {
            return;
        }
        // The channels the step holds a mode of, each by its key in `s`, in `left` and now, by the combined lane of either side.
        let mut lanes: std::collections::BTreeMap<(Option<u32>, usize), Vec<[ChanKey; 3]>> = Default::default();
        let held = (0..s.chans.len()).map(ChanKey::Analog).chain((0..s.digs.len()).map(ChanKey::Digital)).chain((0..s.computed.len()).map(ChanKey::Computed));
        for (n, k) in held.enumerate() {
            let there = match k {
                ChanKey::Analog(_) | ChanKey::Digital(_) => Some((k, k)),
                ChanKey::Computed(j) => {
                    let seq = s.computed[j].0;
                    let at = |p: Option<usize>| p.map(ChanKey::Computed);
                    at(left.computed.iter().position(|c| c.0 == seq)).zip(at(self.computed.iter().position(|c| c.seq == seq)))
                }
                ChanKey::Axis(_) => None,
            };
            let Some((other, now)) = there else { continue };
            let (Some(a), Some(b)) = (s.view_mut(k).copied(), left.view_mut(other).copied()) else { continue };
            if a.mode.is_some() {
                let lane = a.group.flatten().max(b.group.flatten());
                lanes.entry((lane, if lane.is_some() { 0 } else { n })).or_default().push([k, other, now]);
            }
        }
        for lane in lanes.into_values() {
            let was: Vec<(Option<u32>, ValueMode)> = lane.iter().map(|&[_, _, now]| (self.group_of(now), self.mode_of(now))).collect();
            let untouched = lane.iter().zip(&was).all(|(&[_, other, _], w)| left.view_mut(other).and_then(|v| v.mode) == Some(w.1));
            let mixed = was.iter().any(|a| a.0.is_some() && was.iter().any(|b| b.0 == a.0 && b.1 != a.1));
            for ([k, other, now], (_, m)) in lane.into_iter().zip(was) {
                let Some(v) = s.view_mut(k) else { continue };
                let new = v.mode.filter(|_| untouched || mixed).unwrap_or(m);
                v.mode = Some(new);
                if let Some(v) = left.view_mut(other) {
                    v.mode = Some(m);
                }
                if new != m {
                    self.set_mode_of(now, new);
                }
            }
        }
    }

    fn mode_of(&self, k: ChanKey) -> ValueMode {
        match k {
            ChanKey::Analog(i) => self.chans[i].mode,
            ChanKey::Computed(j) => self.computed[j].mode,
            ChanKey::Digital(i) => self.dig(i).mode,
            ChanKey::Axis(_) => ValueMode::default(),
        }
    }

    fn set_mode_of(&mut self, k: ChanKey, m: ValueMode) {
        match k {
            ChanKey::Analog(i) => self.chans[i].mode = m,
            ChanKey::Computed(j) => {
                self.computed[j].mode = m;
                // (The values are kept as the channel shows them.)
                self.reflag_computed(j);
            }
            ChanKey::Digital(i) => self.dig_mut(i).mode = m,
            ChanKey::Axis(_) => {}
        }
    }

    fn analog_ids(&self) -> Vec<String> {
        self.osc.analog.iter().map(|a| a.id.clone()).collect()
    }

    fn put_places_of_new(&mut self, s: &LaneViewState) {
        if !s.has_places() {
            return;
        }
        let new: Vec<usize> = (0..self.computed.len()).filter(|&j| !self.pending_lane(ChanKey::Computed(j)) && s.of_computed(&self.computed[j]).is_none()).collect();
        for &j in &new {
            self.computed[j].order = None;
        }
        for j in new {
            self.computed[j].order = self.new_lane_number();
        }
    }

    fn digital_keys(&self) -> Vec<String> {
        let na = self.osc.analog.len();
        (0..self.osc.digital.len()).map(|i| self.file_key(na + i)).collect()
    }

    /// Every lane's height, place and display limits, and the rest a [`LaneViewState`] holds. An undo of a record step must not take them back (they
    /// change by lane steps, or outside the history), so they are read before the snapshot is put in and given again after it; a
    /// lane step keeps this state, cut down, from before and after its change ([`ViewStep::lanes`]).
    pub(crate) fn lane_view_state(&self) -> LaneViewState {
        LaneViewState {
            ids: self.analog_ids(),
            chans: self.chans.iter().map(|c| Some(LaneView::of_chan(c))).collect(),
            computed: self.computed.iter().map(|c| (c.seq, LaneView::of_computed(c))).collect(),
            axes: self.axes.iter().map(|a| (a.id, a.place)).collect(),
            list: Some(self.axes.clone()),
            hviz: self.hviz.map(|h| (h, if let Some(ChanKey::Computed(j)) = h.chan { self.computed.get(j).map(|c| c.seq) } else { None })),
            levels: [None; 2],
            digital: self.digital_keys(),
            digs: (0..self.osc.digital.len()).map(|i| Some(LaneView::of_digital(self.digital_visible.get(i).copied().unwrap_or(true), &self.dig(i)))).collect(),
            hid: Some((self.hide_memo.clone(), self.computed.iter().map(|c| c.seq).collect())),
        }
    }

    /// The state goes back channel by channel. While the file channel list keeps its length (every undo step but a
    /// merge's) a channel is the one at the same index: its id may have changed since the snapshot (the code page is no
    /// undo step), its index has not. A merge changes the length: then a channel is known by its id, while the ids are
    /// unique in both lists, and takes its own state wherever it now stands; a channel the saved state does not know
    /// (or does not touch) keeps what it has, as do all of them when ids repeat.
    ///
    /// The numbers of a mixed view count all its rows: when the channels of either kind cannot be told, no row takes one.
    /// Nor does a channel go into a combined lane, whose other channels cannot be told; a combined lane one of whose channels is
    /// gone is not made again.
    ///
    /// It says how the channels are shown, not what is shown: the values have to be calculated after it.
    pub(crate) fn put_lane_view_state(&mut self, s: &LaneViewState) {
        let analog = places(&self.analog_ids(), &s.ids);
        let digital = places(&self.digital_keys(), &s.digital);
        let mixed = self.mixed() || s.digs.iter().flatten().any(|v| matches!(v.order, Some(Some(_))));
        let numbers = !mixed || (analog.is_some() && digital.is_some());
        let ranked = analog.is_some() && numbers;
        let told = analog.is_some();
        let of = |v: &LaneView| if numbers { *v } else { v.without_place() };
        let of = |v: &LaneView| if told { of(v) } else { LaneView { group: None, ..of(v) } };
        for (c, k) in self.chans.iter_mut().zip(analog.into_iter().flatten()) {
            if let Some(v) = k.and_then(|k| s.chans[k].as_ref()) {
                of(v).put_chan(c);
            }
        }
        for c in &mut *self.computed {
            if let Some(v) = s.of_computed(c) {
                of(v).put_computed(c);
            }
        }
        for (i, k) in digital.into_iter().flatten().enumerate() {
            let Some(v) = k.and_then(|k| s.digs[k].as_ref()) else { continue };
            self.digital_visible.resize(self.osc.digital.len(), true);
            let (mut visible, mut flags) = (self.digital_visible[i], self.dig(i));
            of(v).put_digital(&mut visible, &mut flags);
            self.digital_visible[i] = visible;
            if flags != self.dig(i) {
                *self.dig_mut(i) = flags;
            }
        }
        if told && s.chans.iter().flatten().chain(s.computed.iter().map(|c| &c.1)).any(|v| v.group.is_some()) {
            let here = |c: &(u64, LaneView)| self.computed.iter().any(|x| x.seq == c.0);
            let broken = s.computed.iter().filter(|c| !here(c)).filter_map(|c| c.1.group.flatten()).collect();
            self.settle_groups(&broken);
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
        let rate = |app: &App| app.active_doc().unwrap().osc.rate_r;
        let own = rate(&app);
        app.apply_file_rate(0, "1250").unwrap();
        assert_ne!(rate(&app), own);
        app.dispatch(Command::Undo);
        assert_eq!((rate(&app), app.active_doc().unwrap().redo.len()), (own, 1));
        app.active_doc_mut().unwrap().selection = [ChanKey::Analog(0)].into();
        app.dispatch(Command::ZoomY(true));
        let zoomed = app.active_doc().unwrap().chans[0].height;
        assert!(zoomed.is_some());
        assert!(app.active_doc().unwrap().redo.is_empty(), "the lane step cleared the redo of the record step");
        app.dispatch(Command::Redo);
        assert_eq!((rate(&app), app.active_doc().unwrap().chans[0].height), (own, zoomed), "nothing to redo");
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
        let height = |h| Some(LaneView { height: Some(h), ..LaneView::default() });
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
            let (top, h) = (tops[d], rows[d].h);
            assert_eq!(drop_zone(doc, &rows, &tops, top + h * 0.4), Some(DropZone::Between(d)), "a discrete row is combined with nothing");
            assert_eq!(drop_zone(doc, &rows, &tops, top + h * 0.6), Some(DropZone::Between(d + 1)));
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
        app.apply_file_rate(0, "1250").unwrap();
        let moved_key = *analog.last().unwrap();
        {
            let d = app.active_doc_mut().unwrap();
            assert!(d.move_lanes(&[moved_key], 0));
            d.set_lane_heights(&[vec![analog[2]]], 150.0);
        }
        let (ranks, heights) = (app.active_doc().unwrap().chans.iter().map(|c| c.order).collect::<Vec<_>>(), (app.active_doc().unwrap().height_factor(analog[2]), app.active_doc().unwrap().height_factor(moved_key)));
        app.dispatch(Command::Undo);
        let d = app.active_doc().unwrap();
        assert_ne!(d.osc.rate_r, 1250.0, "the rate was undone");
        assert_eq!(d.chans.iter().map(|c| c.order).collect::<Vec<_>>(), ranks, "the places stay");
        assert_eq!(keys(&app)[0], moved_key, "the moved lane is still first");
        assert_eq!((d.height_factor(analog[2]), d.height_factor(moved_key)), heights, "the heights stay");
    }
}
