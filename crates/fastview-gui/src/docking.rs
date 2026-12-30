//! The diagram panes as docking panes: all four
//! may float, close, resize and auto-hide. Each pane is a dockable unit; a unit
//! docks on a frame edge, beside another (splitting its slot) or as a tab
//! of another's tabbed group (a caption acts on the whole group, a tab
//! pulled out of the strip floats that pane alone).

use eframe::egui::{Pos2, Rect, Vec2};

use crate::paneid::{PaneId, PaneMap};

/// A frame edge, or a side of a pane.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Edge {
    Left,
    Right,
    Top,
    Bottom,
}

impl Edge {
    pub const ALL: [Edge; 4] = [Edge::Left, Edge::Right, Edge::Top, Edge::Bottom];

    /// Left / right edges hold a column (their extent is a width).
    pub fn vertical(self) -> bool {
        matches!(self, Edge::Left | Edge::Right)
    }

    pub fn opposite(self) -> Edge {
        match self {
            Edge::Left => Edge::Right,
            Edge::Right => Edge::Left,
            Edge::Top => Edge::Bottom,
            Edge::Bottom => Edge::Top,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Edge::Left => "left",
            Edge::Right => "right",
            Edge::Top => "top",
            Edge::Bottom => "bottom",
        }
    }

    fn from_name(s: &str) -> Option<Edge> {
        Edge::ALL.into_iter().find(|e| e.name() == s)
    }
}

/// Where a docked unit sits (smart docking's drops).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Spot {
    /// Its own container on a frame edge — `outer` when an edge marker put
    /// it there (outermost), else the document area's group (innermost).
    Edge { edge: Edge, outer: bool },
    /// Beside that unit, splitting its slot in its container, on that side
    /// of it.
    Beside(PaneId, Edge),
    /// A tab of that unit's tabbed group.
    Tab(PaneId),
}

/// What a smart-docking marker does on the drop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Drop {
    /// A frame-edge marker (outer) or a side arrow over the document area.
    Edge(Edge, bool),
    /// A side arrow of the five-way group over a docked pane.
    Beside(Edge),
    /// The five-way group's centre: tab into that pane.
    Tab,
}

/// The VS2008 smart-docking markers:
/// side markers 36 × 35 (left / right) and 35 × 36 (top / bottom), the
/// centre 31 × 30, the five-way group 110 × 110.
pub const MARKER_LR: Vec2 = Vec2::new(36.0, 35.0);
pub const MARKER_TB: Vec2 = Vec2::new(35.0, 36.0);
pub const MARKER_CENTRE: Vec2 = Vec2::new(31.0, 30.0);
pub const GROUP_SIDE: f32 = 110.0;

/// A length of the markers' geometry at the display scale.
fn sv(v: Vec2) -> Vec2 {
    Vec2::new(crate::dpi::s(v.x), crate::dpi::s(v.y))
}

/// An edge marker's size at the display scale (the constants are the 100 % sizes).
fn marker_size(e: Edge) -> Vec2 {
    sv(if e.vertical() { MARKER_LR } else { MARKER_TB })
}

/// The five-way group's centre marker at the display scale.
pub fn marker_centre() -> Vec2 {
    sv(MARKER_CENTRE)
}

/// The five-way group's side at the display scale.
pub fn group_side() -> f32 {
    crate::dpi::s(GROUP_SIDE)
}

/// How far in from the frame's edges the edge markers lie (16 px at 100 %).
fn marker_inset() -> f32 {
    crate::dpi::s(16.0)
}

/// The four edge markers: 16 px in from the frame client's edges, centred
/// along them; all four are allowed.
pub fn edge_markers(client: Rect) -> [(Rect, Drop); 4] {
    let (cx, cy) = ((client.left() + client.right()) / 2.0, (client.top() + client.bottom()) / 2.0);
    Edge::ALL.map(|e| {
        let s = marker_size(e);
        let (hw, hh) = ((s.x / 2.0).trunc(), (s.y / 2.0).trunc());
        let m = marker_inset();
        let min = match e {
            Edge::Left => Pos2::new(client.left() + m, cy - hh),
            Edge::Right => Pos2::new(client.right() - s.x - m, cy - hh),
            Edge::Top => Pos2::new(cx - hw, client.top() + m),
            Edge::Bottom => Pos2::new(cx - hw, client.bottom() - s.y - m),
        };
        (Rect::from_min_size(min, s), Drop::Edge(e, true))
    })
}

/// The five-way group centred on `host`:
/// side markers at the 110 px square's edges, the centre in its middle.
/// Over a docked pane the sides dock beside it and the centre tabs into
/// it; over the document area the sides dock on that
/// frame edge innermost and there is no centre (`over_pane` false).
pub fn five_way(host: Rect, over_pane: bool) -> Vec<(Rect, Drop)> {
    let t = group_side();
    let o = Pos2::new(((host.left() + host.right() - t) / 2.0).trunc(), ((host.top() + host.bottom() - t) / 2.0).trunc());
    let mut v: Vec<(Rect, Drop)> = Edge::ALL
        .iter()
        .map(|&e| {
            let s = marker_size(e);
            let at = match e {
                Edge::Left => Vec2::new(0.0, ((t - s.y) / 2.0).trunc()),
                Edge::Right => Vec2::new(t - s.x, ((t - s.y) / 2.0).trunc()),
                Edge::Top => Vec2::new(((t - s.x) / 2.0).trunc(), 0.0),
                Edge::Bottom => Vec2::new(((t - s.x) / 2.0).trunc(), t - s.y),
            };
            (Rect::from_min_size(o + at, s), if over_pane { Drop::Beside(e) } else { Drop::Edge(e, false) })
        })
        .collect();
    if over_pane {
        let c = marker_centre();
        v.push((Rect::from_min_size(o + Vec2::new(((t - c.x) / 2.0).trunc(), ((t - c.y) / 2.0).trunc()), c), Drop::Tab));
    }
    v
}

/// The marker under the pointer: the centre first, then the sides, then
/// the edges.
pub fn hit_marker(markers: &[(Rect, Drop)], p: Pos2) -> Option<Drop> {
    let rank = |d: &Drop| match d {
        Drop::Tab => 0,
        Drop::Beside(_) | Drop::Edge(_, false) => 1,
        Drop::Edge(_, true) => 2,
    };
    let mut hit: Vec<&(Rect, Drop)> = markers.iter().filter(|(r, _)| r.contains(p)).collect();
    hit.sort_by_key(|(_, d)| rank(d));
    hit.first().map(|(_, d)| *d)
}

/// The docked size a drop gives, along the drop's axis (the drop preview and
/// the dock itself both take it): on a frame edge the floating size capped at
/// half the area; beside a pane min(the floating size, half the pane). `size` the
/// floating pane's, `area` the frame client's or the target pane's.
pub fn dock_extent(drop: Drop, size: Vec2, area: Rect) -> f32 {
    match drop {
        Drop::Edge(e, _) | Drop::Beside(e) => {
            let (s, a) = (if e.vertical() { size.x } else { size.y }, if e.vertical() { area.width() } else { area.height() });
            s.min(a / 2.0)
        }
        Drop::Tab => 0.0,
    }
}

/// How deep a group was when it was last docked: its size across its edge, or its share beside another group.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LastDocked {
    /// The size is a width.
    pub width: bool,
    pub extent: f32,
}

/// The size a group's drop is worked out with ([`dock_extent`]): its window's `size`, but as deep as it was last docked
/// (`last`), when that was on the drop's axis. (An outside window is much larger than its pane was.)
pub fn drop_size(drop: Drop, size: Vec2, last: Option<LastDocked>) -> Vec2 {
    let (Drop::Edge(e, _) | Drop::Beside(e)) = drop else { return size };
    match last {
        Some(l) if l.width && e.vertical() => Vec2::new(l.extent, size.y),
        Some(l) if !l.width && !e.vertical() => Vec2::new(size.x, l.extent),
        _ => size,
    }
}

/// A block's size when it docks at its create size: at least half the documents' area `span` across its edge
/// → that half, rounded down.
pub fn start_extent(size: f32, span: f32) -> f32 {
    let allowed = (span / 2.0).floor();
    if size >= allowed {
        allowed
    } else {
        size
    }
}

/// The width the documents' area keeps at least when a block docks at its create size beside it: two record
/// tabs at their narrowest and the list button (200 pt), on the display's scale. A create size grown with the
/// display (#155) would otherwise squeeze the area at 1280 wide.
pub const MDI_MIN_PT: f32 = 200.0;
/// The narrowest a block is clamped to by [`keep_mdi_room`] (100 pt).
pub const CLAMPED_MIN_PT: f32 = 100.0;

/// `size`, a block's width at its create size, clamped so that `span` (the width the earlier blocks leave) keeps
/// [`MDI_MIN_PT`] for the documents and the floor of each of the `later` blocks still to dock beside it (its
/// [`CLAMPED_MIN_PT`] and a divider), the block itself staying at least [`CLAMPED_MIN_PT`] wide.
pub fn keep_mdi_room(size: f32, span: f32, later: usize) -> f32 {
    // (the dividers between the area and the blocks take 6 pt of the span)
    let floor = crate::dpi::s(CLAMPED_MIN_PT);
    let room = crate::dpi::s(MDI_MIN_PT + 6.0) + later as f32 * (floor + crate::dpi::s(DIVIDER_PX));
    size.min((span - room).max(floor)).min(size.max(floor))
}

/// The characteristics' panel beside a docked plane: as wide as it is given, and the least it and the plane take
/// (points at 100 %).
pub const CHARS_W: f32 = 300.0;
pub const CHARS_LEAST: f32 = 180.0;
pub const PLANE_LEAST_W: f32 = 240.0;

/// How a group at the left or right edge grows for the characteristics' panel of the plane in front ([`CHARS_W`]). Its
/// own size, the base, is what is stored and dragged; the growth is worked out anew in every pass and stored nowhere.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Growth {
    /// What it would grow by; 0 for a group that does not.
    pub want: f32,
    /// The widest it grows to: the documents and the blocks after it keep theirs.
    pub room: f32,
    /// The least the plane takes of it, its window's frame included.
    pub least: f32,
}

impl Growth {
    /// The growth of a plane's group that may become `room` wide, `frame` of it round what the plane and the panel share
    /// ([`pane_frame`]). None where even that has no room for the two.
    pub fn in_room(room: f32, frame: f32) -> Growth {
        let s = crate::dpi::s;
        let least = s(PLANE_LEAST_W) + frame;
        if room < least + s(CHARS_LEAST) {
            return Growth::default();
        }
        Growth { want: s(CHARS_W), room, least }
    }

    /// The size shown for the size `base`: that much more, at most the room, but never less than its own.
    pub fn total(&self, base: f32) -> f32 {
        if self.want == 0.0 {
            return base;
        }
        base.max((base + self.want).min(self.room))
    }

    /// The base after a drag of the divider that gives the group `size` in all; it was `base`. Below the room it is the
    /// size less the whole growth, so that [`Self::total`] shows that size again; a group pulled narrower stops where the
    /// plane has its least width beside the panel. At the room the divider of a group that has grown stops, a drag past it
    /// too: the base stays what it was when it fills the room already, else it is the least that does; a size with a
    /// growth in it is never the base. A group wider than the room by itself has not grown: it is dragged as any other.
    pub fn dragged(&self, size: f32, base: f32) -> f32 {
        if self.want == 0.0 {
            return size;
        }
        if size >= self.room {
            return if base > self.room { size } else { base.max(self.room - self.want) };
        }
        if size == self.total(base) {
            return base;
        }
        let least = self.least.min(self.room - self.want).min(base);
        (size - self.want).max(least)
    }
}

/// What a group's width loses to the frames round the content of its front pane: the window's border, a point at each
/// side, and in a group with a tab strip (`tabbed`) the tab control's.
pub fn pane_frame(tabbed: bool) -> f32 {
    2.0 + if tabbed { 2.0 * crate::dpi::s(GROUP_FRAME_PX) } else { 0.0 }
}

/// What a docked or slid-out group's width holds of a [`Growth`].
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Grown {
    /// What it has grown by in this pass.
    pub now: f32,
    /// What it grows by with the characteristics shown.
    pub shown: f32,
}

/// Swap two tabs of a strip's order.
pub fn swap_tabs<T: PartialEq + Copy>(order: &mut [T], a: T, b: T) {
    if let (Some(i), Some(j)) = (order.iter().position(|&x| x == a), order.iter().position(|&x| x == b)) {
        order.swap(i, j);
    }
}

/// Where a unit is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    Docked,
    /// In a window of its own drawn inside the main window: where outside windows are not made (Linux, macOS,
    /// embedded viewports, a failed creation), and while a caption drag moves it (#156).
    Floating,
    /// Pinned off: a button on its edge's auto-hide strip.
    AutoHide,
    /// In a native window of its own outside the main window, a full window not owned by it (Windows, #156, #423;
    /// `views::outside`). Its `float_rect` is the window's outer corner and client size in the main window's points
    /// from the main window's client corner. Never stored: the workspace keeps the place it docks back to.
    Outside,
}

impl Place {
    /// In a window of its own (in the main window or outside it).
    pub fn floats(self) -> bool {
        matches!(self, Place::Floating | Place::Outside)
    }
}

/// A docking pane's caption height: 20 px at 100 %, 29 / 33 at 125 / 150 % (it grows with the system
/// font), between and beyond along the nearest two.
pub fn pane_caption_h() -> f32 {
    crate::dpi::measured(20.0, 29.0, 33.0)
}

/// Where the pointer is inside a mini-frame that a pane tab pulled out of its group opens as: the frame's outer
/// corner is 4 px left of and 27 px above the pane's own (at 100 %), the caption's height above the pane's corner
/// with the frame's border and title row — so the caption grows the part above it. The mini-frame's own frame is
/// egui's window frame, which stays at its 7 px (not scaled), so the 4 and the 7 stay raw.
pub fn tab_float_grab() -> Vec2 {
    Vec2::new(4.0, pane_caption_h() + 7.0)
}

/// A caption drag detaches once the pointer is more than the system drag
/// distance (4 px at 100 %) from the press along an
/// axis. The pointer need not leave the pane (it once had to, #90).
pub const DRAG_PX: f32 = 4.0;
/// Hovering a strip button this long shows the pane.
pub const HOVER_S: f64 = 0.4;
/// The slid-out pane is checked this often and slides back when the
/// pointer is outside it and its button.
pub const CHECK_S: f64 = 0.7;
/// The slide moves 1/12 of the extent per step.
pub const SLIDE_STEPS: f32 = 12.0;
/// The divider beside a slid-out pane (the pane's splitter window: the
/// brush between the view and the pane, 4 px).
pub const DIVIDER_PX: f32 = 4.0;
/// The frame a tab control draws around its pane inside a docked group
/// (3 px on the side facing the view; a slid-out pane has none).
pub const GROUP_FRAME_PX: f32 = 3.0;
/// The splitter brush between two panes docked beside each other (4 px).
pub const SLOT_GAP_PX: f32 = 4.0;
/// The narrowest an auto-hide strip button shrinks to along its strip, at 100 % (#418): as the pane tab row's tabs
/// shrink to a minimum before tabs drop out, the strip's buttons do.
pub const STRIP_MIN_PX: f32 = 80.0;

/// How many of a group's strip buttons show: all of them while they fit `avail` at their natural lengths or shrunk
/// evenly down to `min` each, else as many as fit at `min` (at least one), a window of them (#418).
pub fn strip_capacity(natural: &[f32], avail: f32, min: f32) -> usize {
    if natural.iter().sum::<f32>() <= avail {
        return natural.len();
    }
    // The buttons that would fit at `min` (a shorter one at its own length), counting the longest first: any
    // window of that many fits.
    let mut at_min: Vec<f32> = natural.iter().map(|&x| x.min(min)).collect();
    at_min.sort_by(|a, b| b.total_cmp(a));
    let (mut used, mut k) = (0.0, 0);
    for x in at_min {
        used += x;
        if used > avail {
            break;
        }
        k += 1;
    }
    k.clamp(1, natural.len().max(1)).min(natural.len())
}

/// The lengths of buttons of natural lengths `natural` in `avail`: as they are while they fit, else the longer ones
/// shrink to one common length so that together they fill `avail` (the shorter ones keep their own). No length is
/// below 1 unless `avail` is.
pub fn strip_lens(natural: &[f32], avail: f32) -> Vec<f32> {
    if natural.iter().sum::<f32>() <= avail {
        return natural.to_vec();
    }
    let mut sorted = natural.to_vec();
    sorted.sort_by(|a, b| a.total_cmp(b));
    let (mut left, mut k) = (avail, sorted.len());
    for &x in &sorted {
        if x * k as f32 <= left {
            left -= x;
            k -= 1;
        } else {
            break;
        }
    }
    let level = if k == 0 { f32::INFINITY } else { (left / k as f32).max(1.0) };
    natural.iter().map(|&x| x.min(level)).collect()
}

/// The first button of the window of `cap` among `n`: the window the last frame had (`prev`), moved no more than
/// needed to hold the front button `front` when `reaim` (the front changed, the window or the pane list changed: a
/// hover or a click on a button of the window never moves the window under the pointer), and kept inside the buttons.
pub fn strip_first(n: usize, cap: usize, front: usize, prev: usize, reaim: bool) -> usize {
    let last = n.saturating_sub(cap.max(1));
    let mut first = prev.min(last);
    if reaim {
        if front < first {
            first = front;
        } else if front >= first + cap {
            first = front + 1 - cap;
        }
    }
    first.min(last)
}

/// The smallest a slid-out pane is dragged to by its divider.
pub const SLIDE_MIN_PX: f32 = 60.0;

/// One dockable unit's state.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Dockable {
    pub place: Place,
    /// Where it sits while docked.
    pub spot: Spot,
    /// Its docked size across its edge (or its share beside the other)
    /// from the last drop; `None` the create size. `gen` counts the drops
    /// (a new panel takes the new size).
    pub extent: Option<f32>,
    pub gen: u32,
    /// Its block's place in the docked blocks' order: blocks
    /// are laid out in ascending order, each spanning the space the
    /// earlier ones left. An outer-edge drop goes before every pane block,
    /// an inner one after them.
    pub order: i32,
    /// `RectRecentFloat`: where it floats; None until it first
    /// floats — then the create rect at the frame's client top-left.
    pub float_rect: Option<Rect>,
    /// The create size (500 × 500, the frequency diagram 200 × 200).
    pub create: Vec2,
    /// Auto-hide: shown (sliding out) or not, the slide 0…1, the hover
    /// start on its button and the next hide check.
    pub out: bool,
    pub slide: f32,
    /// The size across its edge a divider drag left it (the slid-out
    /// pane's own; the docked size is not touched); `None` the create size.
    pub slide_extent: Option<f32>,
    hover_since: Option<f64>,
    next_check: f64,
    /// How deep it (or the group it was a tab of) was when it was last docked in this run.
    pub last_docked: Option<LastDocked>,
    /// A show with activation asked for (the ribbon's toggle): the next
    /// frame slides the group out and starts the hide check's timer.
    show_req: bool,
}

impl Dockable {
    pub fn new(create: Vec2, spot: Spot) -> Dockable {
        Dockable { place: Place::Docked, spot, extent: None, gen: 0, order: 0, float_rect: None, create, out: false, slide: 0.0, slide_extent: None, hover_since: None, next_check: 0.0, last_docked: None, show_req: false }
    }

    /// The recent floating rect, or the create rect at `origin`.
    pub fn float_at(&self, origin: Pos2) -> Rect {
        self.float_rect.unwrap_or_else(|| Rect::from_min_size(origin, self.create_size()))
    }

    /// The create size on this display: the stored (100 %) size through the display scale.
    pub fn create_size(&self) -> Vec2 {
        Vec2::new(crate::dpi::s(self.create.x), crate::dpi::s(self.create.y))
    }

    /// A caption double-click: floating or outside → back to
    /// its dock, docked → floating at its recent floating rect (outside on
    /// Windows, `views::outside`); ignored auto-hidden.
    pub fn double_click(&mut self, origin: Pos2) {
        match self.place {
            Place::Docked => {
                self.float_rect = Some(self.float_at(origin));
                self.place = Place::Floating;
            }
            Place::Floating | Place::Outside => self.place = Place::Docked,
            Place::AutoHide => {}
        }
    }

    /// The pin: docked → auto-hide, auto-hide → docked.
    pub fn pin(&mut self) {
        self.place = match self.place {
            Place::Docked => Place::AutoHide,
            Place::AutoHide => Place::Docked,
            p => p,
        };
        (self.out, self.slide, self.hover_since, self.show_req) = (false, 0.0, None, false);
    }

    /// A caption drag of a docked unit: it detaches when the pointer is more
    /// than the drag distance ([`DRAG_PX`], grown with the display scale)
    /// from `press` along either axis, wherever it is; then
    /// it floats with the caption still under the pointer. `pane` is the
    /// pane's rect, to keep the grab point. True when it detached.
    pub fn drag_detach(&mut self, press: Pos2, now: Pos2, pane: Rect, origin: Pos2) -> bool {
        let reach = crate::dpi::s(DRAG_PX);
        let d = now - press;
        if self.place != Place::Docked || (d.x.abs() <= reach && d.y.abs() <= reach) {
            return false;
        }
        let size = self.float_at(origin).size();
        let cap = pane_caption_h();
        let grab = Vec2::new((press.x - pane.left()).min(size.x - cap).max(0.0), (press.y - pane.top()).clamp(0.0, cap));
        self.float_rect = Some(Rect::from_min_size(now - grab, size));
        self.place = Place::Floating;
        true
    }

    /// Its panes hidden: an auto-hidden one is back in its strip.
    pub fn hide(&mut self) {
        (self.out, self.slide, self.hover_since, self.show_req) = (false, 0.0, None, false);
    }

    /// The ribbon's toggle on an auto-hidden group (the pane shown with
    /// activation): it slides out, to be taken back by the next
    /// hide check unless the pointer is on it or something holds it
    /// (toggled in or out, it never closes and the ribbon's button never
    /// checks; a second later it is back in its strip). A group not
    /// auto-hidden is left alone.
    pub fn request_show(&mut self) {
        if self.place == Place::AutoHide {
            self.show_req = true;
        }
    }

    /// Tests: a slide out has been asked for ([`Dockable::request_show`]).
    #[cfg(test)]
    pub fn show_requested(&self) -> bool {
        self.show_req
    }

    /// Whether the group is in auto-hide mode (shown from its strip, not
    /// docked): the ribbon's buttons for its panes do not check.
    pub fn auto_hidden(&self) -> bool {
        self.place == Place::AutoHide
    }

    /// When it next needs a frame, in seconds from `now`: at once while it
    /// slides, when the hover on its button reaches the open time, at the
    /// next hide check while it is out; None when resting in.
    pub fn wake_in(&self, now: f64) -> Option<f64> {
        if self.place != Place::AutoHide {
            return None;
        }
        if self.slide != if self.out { 1.0 } else { 0.0 } {
            return Some(0.0);
        }
        let at = if self.out { Some(self.next_check) } else { self.hover_since.map(|s| s + HOVER_S) };
        at.map(|t| (t - now).max(0.0))
    }

    /// Whether the pointer was on its strip button in the last frame.
    #[cfg(test)]
    pub fn on_button(&self) -> bool {
        self.hover_since.is_some()
    }

    /// One frame of an auto-hidden unit: hovering its button 400 ms or a
    /// click shows it; every 700 ms a shown one slides back when the pointer
    /// is outside it and its button (not while `held`: a menu up or the
    /// focus in the pane); the slide moves 1/12 per frame.
    pub fn auto_hide_frame(&mut self, now: f64, on_button: bool, clicked: bool, in_pane: bool, held: bool) {
        if self.place != Place::AutoHide {
            return;
        }
        if std::mem::take(&mut self.show_req) && !self.out {
            self.out = true;
            self.next_check = now + CHECK_S;
        }
        if on_button {
            let since = *self.hover_since.get_or_insert(now);
            if !self.out && (clicked || now - since >= HOVER_S) {
                self.out = true;
                self.next_check = now + CHECK_S;
            }
        } else {
            self.hover_since = None;
        }
        if self.out && now >= self.next_check {
            self.next_check = now + CHECK_S;
            if !in_pane && !on_button && !held {
                self.out = false;
            }
        }
        let target = if self.out { 1.0 } else { 0.0 };
        let step = 1.0 / SLIDE_STEPS;
        // Fully out or in, it rests there.
        if self.slide < target {
            self.slide = (self.slide + step).min(1.0);
        } else if self.slide > target {
            self.slide = (self.slide - step).max(0.0);
        }
    }
}

/// Every pane's docking state, by pane.
#[derive(Debug, Clone, PartialEq)]
pub struct Docks(PaneMap<Dockable>);

impl std::ops::Index<PaneId> for Docks {
    type Output = Dockable;
    fn index(&self, u: PaneId) -> &Dockable {
        &self.0[u]
    }
}

impl std::ops::IndexMut<PaneId> for Docks {
    fn index_mut(&mut self, u: PaneId) -> &mut Dockable {
        &mut self.0[u]
    }
}

impl Default for Docks {
    /// The start-up docking (with no saved workspace): the vector diagram docked on the right first,
    /// the circle one attached to it as a tab, the differential one docked on the right
    /// next (so inside it), the frequency one (200 tall) on the bottom last —
    /// spanning only what the two right blocks leave.
    fn default() -> Docks {
        let big = Vec2::splat(500.0);
        let edge = |e: Edge, size: Vec2, order: i32| Dockable { order, ..Dockable::new(size, Spot::Edge { edge: e, outer: true }) };
        Docks::of([
            edge(Edge::Right, big, 0),
            Dockable::new(big, Spot::Tab(PaneId::VECTOR)),
            edge(Edge::Right, big, 1),
            edge(Edge::Bottom, Vec2::splat(200.0), 2),
        ])
    }
}

impl Docks {
    /// The four first diagrams' states, in [`PaneId::FIRST`]'s order.
    fn of(d: [Dockable; 4]) -> Docks {
        Docks(PaneId::FIRST.into_iter().zip(d).collect())
    }

    /// One tabbed group of three on the right and the frequency diagram below it — the
    /// layout the docking tests start from.
    #[cfg(test)]
    pub fn one_group() -> Docks {
        let big = Vec2::splat(500.0);
        Docks::of([
            Dockable::new(big, Spot::Edge { edge: Edge::Right, outer: true }),
            Dockable::new(big, Spot::Tab(PaneId::VECTOR)),
            Dockable::new(big, Spot::Tab(PaneId::VECTOR)),
            Dockable::new(Vec2::splat(200.0), Spot::Beside(PaneId::VECTOR, Edge::Bottom)),
        ])
    }

    /// Every pane, in [`PaneId`] order.
    pub fn ids(&self) -> impl Iterator<Item = PaneId> + '_ {
        self.0.ids()
    }

    /// A new pane (a copy of a diagram, #156) docked as `d` says.
    pub fn add(&mut self, u: PaneId, d: Dockable) {
        self.0.insert(u, d);
    }

    /// Pane `u` goes: a group it heads is handed to another of its tabs, a container it holds alone to a docked
    /// group beside it ([`Docks::leave`]); a spot that still names it then names its host, or takes its own place.
    pub fn remove(&mut self, u: PaneId) {
        if self.0.get(u).is_none() {
            return;
        }
        let next = self.members(u).find(|&m| m != u);
        match next {
            Some(next) => self.hand_group(u, u, next),
            None => self.leave_sized(u, |_| true, None),
        }
        let (host, own) = (self.host(u), self[u].spot);
        for x in self.id_list().into_iter().filter(|&x| x != u) {
            let spot = match self[x].spot {
                Spot::Tab(h) if h == u => Some(if host != u { Spot::Tab(host) } else { own }),
                Spot::Beside(t, e) if t == u => Some(match own {
                    _ if host != u => Spot::Beside(host, e),
                    Spot::Beside(p, _) | Spot::Tab(p) => Spot::Beside(p, e),
                    edge @ Spot::Edge { .. } => edge,
                }),
                _ => None,
            };
            if let Some(s) = spot {
                // Never a spot in or beside itself.
                let own_name = matches!(s, Spot::Tab(t) | Spot::Beside(t, _) if t == x);
                self[x].spot = if own_name { Spot::Edge { edge: self.edge(u), outer: true } } else { s };
            }
        }
        self.0.remove(u);
    }

    /// After [`Docks::remove`] of diagram `gone` (#426): the later diagrams of its type move down one number, and
    /// every spot naming one of them follows it.
    pub fn renumber(&mut self, gone: PaneId) {
        self.0.renumber(gone);
        let f = |p: PaneId| p.renumbered(gone).unwrap_or(p);
        for d in self.0.values_mut() {
            d.spot = match d.spot {
                Spot::Tab(h) => Spot::Tab(f(h)),
                Spot::Beside(t, e) => Spot::Beside(f(t), e),
                s => s,
            };
        }
    }

    /// [`Docks::ids`] collected, for a loop that changes the states.
    fn id_list(&self) -> Vec<PaneId> {
        self.ids().collect()
    }

    /// The unit whose tabbed group `u` shows in: a docked tab follows its
    /// host wherever that is (a tab pulled out floats alone).
    pub fn host(&self, u: PaneId) -> PaneId {
        let mut x = u;
        for _ in 0..self.0.len() {
            match self[x] {
                Dockable { place: Place::Docked, spot: Spot::Tab(h), .. } if h != u => x = h,
                _ => return x,
            }
        }
        u
    }

    /// `root`'s tabbed group, `root` among them.
    pub fn members(&self, root: PaneId) -> impl Iterator<Item = PaneId> + '_ {
        self.ids().filter(move |&u| self.host(u) == root)
    }

    /// The frame edge `u`'s container is on (its own, or the unit's it
    /// sits beside / in).
    pub fn edge(&self, u: PaneId) -> Edge {
        let mut x = u;
        for _ in 0..self.0.len() {
            match self[x].spot {
                Spot::Edge { edge, .. } => return edge,
                Spot::Beside(t, _) | Spot::Tab(t) => x = t,
            }
        }
        Edge::Right
    }

    /// The group whose slot the docked group `u` splits, when that one
    /// shows docked (`shown`: its group has a visible pane); none — `u` is
    /// a container of its own — otherwise, or on a loop.
    pub fn parent(&self, u: PaneId, shown: impl Fn(PaneId) -> bool) -> Option<PaneId> {
        let step = |x: PaneId| match self[x] {
            Dockable { place: Place::Docked, spot: Spot::Beside(t, _), .. } => {
                let p = self.host(t);
                (p != x && self[p].place == Place::Docked && shown(p)).then_some(p)
            }
            _ => None,
        };
        let p = step(u)?;
        let mut q = Some(p);
        for _ in 0..self.0.len() {
            match q {
                Some(x) if x == u => return None,
                Some(x) => q = step(x),
                None => return Some(p),
            }
        }
        None
    }

    /// Dock `u` by `drop` on `target` (a docked group; beside / into it),
    /// `extent` its docked size ([`dock_extent`]). A group tabbed in brings
    /// its tabs along (`AttachToTabWnd` moves every tab).
    pub fn drop_on(&mut self, u: PaneId, drop: Drop, target: Option<PaneId>, extent: f32) {
        let spot = match (drop, target) {
            (Drop::Edge(edge, outer), _) => Spot::Edge { edge, outer },
            (Drop::Beside(e), Some(t)) if t != u => Spot::Beside(t, e),
            (Drop::Tab, Some(t)) if t != u => Spot::Tab(t),
            _ => return,
        };
        if let Spot::Tab(t) = spot {
            for x in self.id_list() {
                if x != u && self[x].spot == Spot::Tab(u) {
                    self[x].spot = Spot::Tab(t);
                }
            }
        }
        let order = match spot {
            Spot::Edge { outer, .. } => {
                let (lo, hi) = (self.0.values().map(|d| d.order).min().unwrap_or(0), self.0.values().map(|d| d.order).max().unwrap_or(0));
                if outer {
                    lo - 1
                } else {
                    hi + 1
                }
            }
            _ => self[u].order,
        };
        let d = &mut self[u];
        (d.spot, d.place, d.order) = (spot, Place::Docked, order);
        if drop != Drop::Tab {
            (d.extent, d.gen) = (Some(extent), d.gen + 1);
        }
    }

    /// The group `u` leaves its slot (floats or is pinned off). When it is
    /// its container's own, a group beside it (`shown` first) takes the
    /// container, keeping its size, and `u` keeps the mirrored place beside
    /// that one, so a redock rebuilds the same container; groups beside a
    /// split slot go to the slot's parent. Its tabs
    /// go along (the tabbed pane moves whole).
    #[cfg(test)]
    pub fn leave(&mut self, u: PaneId, shown: impl Fn(PaneId) -> bool) {
        self.leave_sized(u, shown, None);
    }

    /// [`Docks::leave`] with `own`: the size `u`'s slot has now (what it
    /// leaves of its container). A group that takes the container's place
    /// keeps `u` beside it at that share, so a redock gives `u` the size it
    /// had (#127; the neighbour's share, taken before, grew or shrank it by
    /// the difference). Without it the neighbour's share stands in.
    pub fn leave_sized(&mut self, u: PaneId, shown: impl Fn(PaneId) -> bool, own: Option<Vec2>) {
        let beside: Vec<PaneId> = self.ids().filter(|&c| c != u && matches!(self[c].spot, Spot::Beside(t, _) if self.host(t) == u)).collect();
        match self[u].spot {
            Spot::Edge { edge, .. } => {
                let docked = |c: &&PaneId| self[**c].place == Place::Docked;
                let Some(&taker) = beside.iter().filter(docked).find(|&&c| shown(c)).or_else(|| beside.iter().find(docked)) else { return };
                let Spot::Beside(_, side) = self[taker].spot else { return };
                let size = |d: &Dockable, vertical: bool| d.extent.unwrap_or_else(|| { let c = d.create_size(); if vertical { c.x } else { c.y } });
                let (container, mut share) = (size(&self[u], edge.vertical()), size(&self[taker], side.vertical()));
                // The slot's gap to its neighbour is part of the share
                // (`SLOT_GAP_PX`).
                if let Some(o) = own {
                    share = (if side.vertical() { o.x } else { o.y }) + crate::dpi::s(SLOT_GAP_PX);
                }
                for c in beside.iter().copied().filter(|&c| c != taker) {
                    if let Spot::Beside(_, s) = self[c].spot {
                        self[c].spot = Spot::Beside(taker, s);
                    }
                }
                let (spot, order) = (self[u].spot, self[u].order);
                let t = &mut self[taker];
                (t.spot, t.extent, t.gen, t.order) = (spot, Some(container), t.gen + 1, order);
                let d = &mut self[u];
                (d.spot, d.extent, d.gen) = (Spot::Beside(taker, side.opposite()), Some(share), d.gen + 1);
            }
            Spot::Beside(p, _) => {
                for c in beside {
                    if let Spot::Beside(_, s) = self[c].spot {
                        self[c].spot = Spot::Beside(p, s);
                    }
                }
            }
            Spot::Tab(_) => {}
        }
    }

    /// Tab `m` of `root`'s group
    /// floats alone at `rect`, remembering its tab place. The group's own
    /// unit pulled out hands the group — its place, size and the units
    /// beside it — to `next`, another of its tabs.
    pub fn float_tab(&mut self, m: PaneId, root: PaneId, next: PaneId, rect: Rect) {
        self.hand_group(m, root, next);
        let d = &mut self[m];
        (d.place, d.float_rect, d.out, d.slide) = (Place::Floating, Some(rect), false, 0.0);
    }

    /// The group's own unit `m` leaving it hands the group — its place,
    /// size and the units beside it — to `next`, another of its tabs.
    fn hand_group(&mut self, m: PaneId, root: PaneId, next: PaneId) {
        if m == root && next != root {
            let r = self[root];
            for x in self.id_list().into_iter().filter(|&x| x != next) {
                match self[x].spot {
                    Spot::Tab(h) if h == root => self[x].spot = Spot::Tab(next),
                    Spot::Beside(t, s) if t == root => self[x].spot = Spot::Beside(next, s),
                    _ => {}
                }
            }
            let n = &mut self[next];
            (n.spot, n.extent, n.gen, n.place, n.out, n.slide, n.order) = (r.spot, r.extent, n.gen + 1, r.place, r.out, r.slide, r.order);
            if r.place.floats() {
                n.float_rect = r.float_rect;
            }
            self[root].spot = Spot::Tab(next);
        }
    }

    /// A double-click on tab `m` of the floating group `root` detaches that tab (#162): the pane docks alone
    /// where the group was last docked — the
    /// same edge or slot, its size, the group's place in the blocks' order —
    /// and the others stay floating. The group's own unit docking hands the
    /// group to `next`, another of its tabs.
    pub fn dock_tab_back(&mut self, m: PaneId, root: PaneId, next: PaneId) {
        let r = self[root];
        self.hand_group(m, root, next);
        let d = &mut self[m];
        (d.spot, d.extent, d.order, d.place, d.out, d.slide) = (r.spot, r.extent, r.order, Place::Docked, false, 0.0);
        d.gen += 1;
        // The floating rest remembers the docked pane as its place: its
        // redock joins it as a tab (e.g. the floating vector diagram's caption
        // double-click after the circle diagram docked back puts it in the circle diagram's tabs).
        let rest = if m == root { next } else { root };
        if rest != m {
            self[rest].spot = Spot::Tab(m);
        }
    }

    /// Every unit's workspace entries ([`store`]) under its workspace name ([`PaneId::key`]; copies are not
    /// stored).
    pub fn store_all(&self, v: &mut std::collections::HashMap<String, String>) {
        for (u, d) in self.0.iter() {
            if let Some(k) = u.key() {
                store(k, d, v);
            }
        }
    }

    /// Read back [`Docks::store_all`] — or an older two-unit workspace's units
    /// (`Group` → the vector diagram with its tabs, `Freq` → the frequency diagram).
    pub fn restore_all(&mut self, v: &std::collections::HashMap<String, String>) {
        if v.contains_key("Workspace/Vector/Place") || !v.contains_key("Workspace/Group/Place") {
            for u in self.id_list() {
                if let Some(k) = u.key() {
                    restore(k, &mut self[u], v, None);
                }
            }
        } else {
            restore("Group", &mut self[PaneId::VECTOR], v, Some(PaneId::FREQUENCY));
            restore("Freq", &mut self[PaneId::FREQUENCY], v, Some(PaneId::VECTOR));
        }
    }
}

/// The workspace (saved when the main frame closes and loaded when it
/// opens): each pane's place
/// and recent floating rect under `Workspace/<unit>/…`.
pub fn store(unit: &str, d: &Dockable, v: &mut std::collections::HashMap<String, String>) {
    let place = match d.place {
        // An outside window is never stored: after a restart the diagram is docked where it docks back to (#156).
        Place::Docked | Place::Outside => "docked",
        Place::Floating => "floating",
        Place::AutoHide => "autohide",
    };
    v.insert(format!("Workspace/{unit}/Place"), place.into());
    // A spot beside or in a diagram other than №1 has no name to store (only №1 is stored, #426).
    let spot = match d.spot {
        Spot::Edge { edge, outer } => Some(format!("edge {} {}", edge.name(), if outer { "outer" } else { "inner" })),
        Spot::Beside(u, e) => u.key().map(|k| format!("beside {k} {}", e.name())),
        Spot::Tab(u) => u.key().map(|k| format!("tab {k}")),
    };
    match spot {
        Some(s) => v.insert(format!("Workspace/{unit}/Spot"), s),
        None => v.remove(&format!("Workspace/{unit}/Spot")),
    };
    match d.extent {
        Some(e) => v.insert(format!("Workspace/{unit}/RecentDockedSize"), e.to_string()),
        None => v.remove(&format!("Workspace/{unit}/RecentDockedSize")),
    };
    v.insert(format!("Workspace/{unit}/DockOrder"), d.order.to_string());
    match d.float_rect {
        Some(r) => v.insert(format!("Workspace/{unit}/RectRecentFloat"), format!("{} {} {} {}", r.left(), r.top(), r.right(), r.bottom())),
        None => v.remove(&format!("Workspace/{unit}/RectRecentFloat")),
    };
}

/// Read back what [`store`] wrote (an auto-hidden pane comes back slid in);
/// `legacy` the other unit of an older two-unit workspace's "beside <edge>" / "tab".
pub fn restore(unit: &str, d: &mut Dockable, v: &std::collections::HashMap<String, String>, legacy: Option<PaneId>) {
    d.place = match v.get(&format!("Workspace/{unit}/Place")).map(String::as_str) {
        Some("floating") => Place::Floating,
        Some("autohide") => Place::AutoHide,
        _ => Place::Docked,
    };
    d.float_rect = v.get(&format!("Workspace/{unit}/RectRecentFloat")).and_then(|s| parse_rect(s));
    d.extent = v.get(&format!("Workspace/{unit}/RecentDockedSize")).and_then(|s| s.parse().ok());
    let order = v.get(&format!("Workspace/{unit}/DockOrder")).and_then(|s| s.parse().ok());
    let words: Vec<&str> = v.get(&format!("Workspace/{unit}/Spot")).map_or(Vec::new(), |s| s.split_whitespace().collect());
    match words[..] {
        ["edge", e, o] => {
            if let Some(edge) = Edge::from_name(e) {
                d.spot = Spot::Edge { edge, outer: o == "outer" };
            }
        }
        ["beside", u, e] => {
            if let (Some(u), Some(e)) = (PaneId::from_key(u), Edge::from_name(e)) {
                d.spot = Spot::Beside(u, e);
            }
        }
        ["tab", u] => {
            if let Some(u) = PaneId::from_key(u) {
                d.spot = Spot::Tab(u);
            }
        }
        ["beside", e] => {
            if let (Some(u), Some(e)) = (legacy, Edge::from_name(e)) {
                d.spot = Spot::Beside(u, e);
            }
        }
        ["tab"] => {
            if let Some(u) = legacy {
                d.spot = Spot::Tab(u);
            }
        }
        _ => {}
    }
    // Without an order (an older two-unit workspace): outer blocks first.
    d.order = order.unwrap_or(match d.spot {
        Spot::Edge { outer: true, .. } => -1,
        Spot::Edge { outer: false, .. } => 1,
        _ => 0,
    });
    if d.place == Place::Floating && d.float_rect.is_none() {
        d.place = Place::Docked;
    }
}

/// "l t r b".
pub fn parse_rect(s: &str) -> Option<Rect> {
    let n: Vec<f32> = s.split_whitespace().map(str::parse).collect::<Result<_, _>>().ok()?;
    let [l, t, r, b] = n[..] else { return None };
    (r > l && b > t).then(|| Rect::from_min_max(Pos2::new(l, t), Pos2::new(r, b)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn workspace_round_trip() {
        let mut v = std::collections::HashMap::new();
        let mut d = unit();
        d.double_click(Pos2::new(40.0, 60.0));
        store("Group", &d, &mut v);
        let mut back = unit();
        restore("Group", &mut back, &v, None);
        assert_eq!((back.place, back.float_rect), (Place::Floating, d.float_rect));
        d.double_click(Pos2::ZERO);
        d.pin();
        store("Group", &d, &mut v);
        restore("Group", &mut back, &v, None);
        assert_eq!((back.place, back.out), (Place::AutoHide, false));
        assert_eq!(back.float_rect, d.float_rect, "the recent floating rect is kept docked too");
        restore("Freq", &mut back, &v, None);
        assert_eq!((back.place, back.float_rect), (Place::Docked, None), "nothing stored: the defaults");
    }

    fn unit() -> Dockable {
        Dockable::new(Vec2::new(500.0, 500.0), Spot::Edge { edge: Edge::Right, outer: true })
    }

    /// The markers' places; the hot one.
    #[test]
    fn smart_dock_markers_and_drops() {
        let client = Rect::from_min_max(Pos2::new(0.0, 100.0), Pos2::new(1000.0, 700.0));
        let e = edge_markers(client);
        assert_eq!(e[0].0, Rect::from_min_size(Pos2::new(16.0, 383.0), MARKER_LR), "left: 16 px in, centred");
        assert_eq!(e[1].0.min, Pos2::new(1000.0 - 36.0 - 16.0, 383.0));
        assert_eq!(e[2].0.min, Pos2::new(483.0, 116.0));
        assert_eq!(e[3].0.min, Pos2::new(483.0, 700.0 - 36.0 - 16.0));
        let host = Rect::from_min_max(Pos2::new(600.0, 100.0), Pos2::new(1000.0, 500.0));
        let g = five_way(host, true);
        // The square at (745, 245): left (0, 37), top (37, 0), centre (39, 40).
        assert_eq!(g[0].0.min, Pos2::new(745.0, 282.0));
        assert_eq!(g[2].0.min, Pos2::new(782.0, 245.0));
        assert_eq!(g[4], (Rect::from_min_size(Pos2::new(784.0, 285.0), MARKER_CENTRE), Drop::Tab));
        assert_eq!(hit_marker(&g, Pos2::new(800.0, 300.0)), Some(Drop::Tab));
        assert_eq!(hit_marker(&g, Pos2::new(750.0, 300.0)), Some(Drop::Beside(Edge::Left)));
        assert_eq!(five_way(host, false).len(), 4, "over the documents: no centre");
        assert_eq!(five_way(host, false)[1].1, Drop::Edge(Edge::Right, false));

        // The frequency diagram beside the group; the group floats: the frequency one takes
        // its column.
        let all = |_: PaneId| true;
        let mut d = Docks::one_group();
        d[PaneId::VECTOR].place = Place::Floating;
        d.leave(PaneId::VECTOR, all);
        assert_eq!(d[PaneId::FREQUENCY].spot, Spot::Edge { edge: Edge::Right, outer: true });
        assert_eq!(d[PaneId::VECTOR].spot, Spot::Beside(PaneId::FREQUENCY, Edge::Top), "a redock goes back above it");
        assert_eq!((d[PaneId::FREQUENCY].extent, d[PaneId::VECTOR].extent), (Some(500.0), Some(200.0)), "the column keeps its width");
        assert_eq!(d.members(PaneId::VECTOR).collect::<Vec<_>>(), [PaneId::VECTOR, PaneId::CIRCLE, PaneId::DIFFERENTIAL], "its tabs went along");
        // Dropped into the frequency diagram's tabs: its tabs come too.
        d.drop_on(PaneId::VECTOR, Drop::Tab, Some(PaneId::FREQUENCY), 0.0);
        assert_eq!((d[PaneId::VECTOR].place, d[PaneId::VECTOR].spot), (Place::Docked, Spot::Tab(PaneId::FREQUENCY)));
        assert_eq!(d[PaneId::CIRCLE].spot, Spot::Tab(PaneId::FREQUENCY));
        assert_eq!(d.members(PaneId::FREQUENCY).count(), 4);
        d.drop_on(PaneId::FREQUENCY, Drop::Edge(Edge::Left, true), None, 400.0);
        assert_eq!((d[PaneId::FREQUENCY].spot, d[PaneId::FREQUENCY].extent, d[PaneId::FREQUENCY].gen), (Spot::Edge { edge: Edge::Left, outer: true }, Some(400.0), 2));
        assert_eq!(d.edge(PaneId::CIRCLE), Edge::Left);
        // Sizes: the floating width, at most half the frame; beside, at
        // most half the pane.
        let frame = Rect::from_min_size(Pos2::ZERO, Vec2::new(1000.0, 600.0));
        assert_eq!(dock_extent(Drop::Edge(Edge::Left, true), Vec2::new(420.0, 300.0), frame), 420.0);
        assert_eq!(dock_extent(Drop::Edge(Edge::Right, true), Vec2::new(700.0, 300.0), frame), 500.0);
        assert_eq!(dock_extent(Drop::Edge(Edge::Bottom, false), Vec2::new(700.0, 200.0), frame), 200.0);
        assert_eq!(dock_extent(Drop::Beside(Edge::Top), Vec2::new(300.0, 400.0), frame), 300.0);
        // Back from a window of its own: as deep as it was, on the same axis.
        let (window, last) = (Vec2::new(1080.0, 720.0), Some(LastDocked { width: true, extent: 360.0 }));
        assert_eq!(drop_size(Drop::Edge(Edge::Left, true), window, last), Vec2::new(360.0, 720.0));
        assert_eq!(drop_size(Drop::Beside(Edge::Right), window, last), Vec2::new(360.0, 720.0));
        assert_eq!(drop_size(Drop::Edge(Edge::Bottom, true), window, last), window, "a width says nothing of a height");
        assert_eq!((drop_size(Drop::Tab, window, last), drop_size(Drop::Edge(Edge::Left, true), window, None)), (window, window));
    }

    #[test]
    fn double_click_floats_and_redocks() {
        let mut d = unit();
        d.double_click(Pos2::new(10.0, 80.0));
        assert_eq!(d.place, Place::Floating);
        assert_eq!(d.float_rect, Some(Rect::from_min_size(Pos2::new(10.0, 80.0), Vec2::new(500.0, 500.0))), "first float: the create rect");
        d.float_rect = Some(Rect::from_min_size(Pos2::new(300.0, 300.0), Vec2::new(400.0, 200.0)));
        d.double_click(Pos2::ZERO);
        assert_eq!(d.place, Place::Docked);
        d.double_click(Pos2::ZERO);
        assert_eq!(d.float_rect.unwrap().min, Pos2::new(300.0, 300.0), "then its recent floating rect");
        d.place = Place::AutoHide;
        d.double_click(Pos2::ZERO);
        assert_eq!(d.place, Place::AutoHide, "ignored auto-hidden");
    }

    #[test]
    fn a_drag_detaches_past_the_drag_distance_wherever_the_pointer_is() {
        let pane = Rect::from_min_size(Pos2::new(800.0, 100.0), Vec2::new(500.0, 600.0));
        let press = Pos2::new(900.0, 110.0);
        for scale in [96, 120, 144] {
            crate::dpi::set(scale);
            let reach = crate::dpi::s(DRAG_PX);
            let mut d = unit();
            // Within the drag distance on both axes: not yet.
            assert!(!d.drag_detach(press, press + Vec2::new(reach, 0.0), pane, Pos2::ZERO), "{scale}: x at the distance");
            assert!(!d.drag_detach(press, press + Vec2::new(-reach, reach), pane, Pos2::ZERO), "{scale}: both at the distance");
            // Past it on one axis, the pointer still over the pane.
            assert!(d.drag_detach(press, press + Vec2::new(reach + 1.0, 0.0), pane, Pos2::ZERO), "{scale}: x past");
            assert_eq!(d.place, Place::Floating);
            let r = d.float_rect.unwrap();
            assert!(r.contains(press + Vec2::new(reach + 1.0, 0.0)), "the caption stays under the pointer: {r:?}");
            let mut d = unit();
            assert!(d.drag_detach(press, press + Vec2::new(0.0, reach + 1.0), pane, Pos2::ZERO), "{scale}: y past");
            // A floating one is never pulled out again.
            assert!(!d.drag_detach(press, press + Vec2::new(500.0, 0.0), pane, Pos2::ZERO));
        }
        crate::dpi::set(96);
    }

    /// #418: the strip's buttons keep their lengths while they fit; else the longer ones share one length and the
    /// shorter keep theirs; with no room for even the minimum, a window of buttons holds the front one and the
    /// hovered one never moves the window under the pointer.
    #[test]
    fn strip_buttons_shrink_evenly_then_a_window_holds_the_front_one() {
        let natural = [120.0, 150.0, 90.0, 160.0];
        assert_eq!(strip_capacity(&natural, 600.0, STRIP_MIN_PX), 4);
        assert_eq!(strip_lens(&natural, 600.0), natural.to_vec(), "they fit: as they are");
        // 400 for four: 90 keeps its own, the others share (400 - 90) / 3.
        let lens = strip_lens(&natural, 400.0);
        assert!((lens.iter().sum::<f32>() - 400.0).abs() < 0.01, "{lens:?}");
        assert_eq!(lens[2], 90.0);
        assert!((lens[0] - lens[1]).abs() < 0.01 && (lens[1] - lens[3]).abs() < 0.01 && lens[0] < 120.0, "{lens:?}");
        // 330 holds four at the minimum (4 x 80 = 320) ...
        assert_eq!(strip_capacity(&natural, 330.0, STRIP_MIN_PX), 4);
        // ... 250 three, and 70 one (never none).
        assert_eq!(strip_capacity(&natural, 250.0, STRIP_MIN_PX), 3);
        assert_eq!(strip_capacity(&natural, 70.0, STRIP_MIN_PX), 1);
        // Buttons shorter than the minimum count at their own length.
        assert_eq!(strip_capacity(&[30.0, 30.0, 30.0, 30.0, 30.0], 100.0, STRIP_MIN_PX), 3);
        assert_eq!(strip_capacity(&[30.0, 90.0, 30.0], 100.0, STRIP_MIN_PX), 1);
        assert_eq!(strip_lens(&natural[..1], 70.0), vec![70.0]);
        // The window: the front one out of it moves it by what is needed; one in it does not.
        assert_eq!(strip_first(8, 3, 6, 0, true), 4);
        assert_eq!(strip_first(8, 3, 1, 4, true), 1);
        assert_eq!(strip_first(8, 3, 5, 4, true), 4, "inside: kept");
        assert_eq!(strip_first(8, 3, 7, 4, false), 4, "the front did not change: kept (the wheel's window)");
        assert_eq!(strip_first(8, 3, 0, 9, true), 0);
        assert_eq!(strip_first(3, 3, 2, 5, true), 0, "all shown: from the start");
    }

    #[test]
    fn auto_hide_hover_slide_and_check() {
        let mut d = unit();
        d.pin();
        assert_eq!(d.place, Place::AutoHide);
        d.auto_hide_frame(0.0, true, false, false, false);
        d.auto_hide_frame(0.3, true, false, false, false);
        assert!(!d.out, "under 400 ms");
        d.auto_hide_frame(0.45, true, false, false, false);
        assert!(d.out);
        for k in 0..12 {
            d.auto_hide_frame(0.5 + f64::from(k) * 0.016, false, false, true, false);
        }
        assert_eq!(d.slide, 1.0, "out in 12 steps");
        d.auto_hide_frame(0.7, false, false, true, false);
        assert!(d.slide == 1.0 && d.wake_in(0.7).is_some_and(|t| t > 0.4), "out, it rests until the next check");
        // In the pane at the check: stays; outside at the next check: back.
        d.auto_hide_frame(1.2, false, false, true, false);
        assert!(d.out);
        d.auto_hide_frame(1.5, false, false, false, false);
        assert!(d.out, "not yet the next check");
        d.auto_hide_frame(1.95, false, false, false, false);
        assert!(!d.out);
        d.pin();
        assert_eq!((d.place, d.slide), (Place::Docked, 0.0));
    }

    /// The ribbon's toggle on an auto-hidden group (#64): it slides out and
    /// the next hide check takes it back with the pointer elsewhere; a
    /// docked group is left alone, a group already out stays out.
    #[test]
    fn a_shown_auto_hidden_group_is_taken_back_by_the_next_check() {
        let mut docked = unit();
        docked.request_show();
        docked.auto_hide_frame(0.0, false, false, false, false);
        assert!(!docked.out && docked.place == Place::Docked, "a docked group has no slide");
        let mut d = unit();
        d.pin();
        assert!(d.auto_hidden());
        d.request_show();
        d.auto_hide_frame(0.0, false, false, false, false);
        assert!(d.out, "shown at once");
        for k in 1..14 {
            d.auto_hide_frame(f64::from(k) * 0.016, false, false, false, false);
        }
        assert_eq!(d.slide, 1.0);
        d.auto_hide_frame(0.5, false, false, false, false);
        assert!(d.out, "not before the check's 700 ms");
        d.auto_hide_frame(0.75, false, false, false, false);
        assert!(!d.out, "taken back by the first check, nothing holding it");
        // With the pointer on the pane, or the focus in it, it stays.
        d.request_show();
        d.auto_hide_frame(1.0, false, false, false, false);
        d.auto_hide_frame(1.8, false, false, true, false);
        d.auto_hide_frame(2.6, false, false, false, true);
        assert!(d.out);
        // The request is used once: asked while out it does not restart
        // the timer.
        d.request_show();
        d.auto_hide_frame(2.7, false, false, false, false);
        d.auto_hide_frame(3.35, false, false, false, false);
        assert!(!d.out);
        // A pin / hide drops a request not yet used.
        d.request_show();
        d.hide();
        d.auto_hide_frame(4.0, false, false, false, false);
        assert!(!d.out);
    }

    /// `FloatTab`: a tab pulled out floats alone; the
    /// group's own unit pulled out hands the group to another tab.
    #[test]
    fn a_tab_pulled_out_floats_alone() {
        let r = Rect::from_min_size(Pos2::new(50.0, 60.0), Vec2::splat(300.0));
        let mut d = Docks::one_group();
        d.float_tab(PaneId::CIRCLE, PaneId::VECTOR, PaneId::CIRCLE, r);
        assert_eq!((d[PaneId::CIRCLE].place, d[PaneId::CIRCLE].spot, d.host(PaneId::CIRCLE)), (Place::Floating, Spot::Tab(PaneId::VECTOR), PaneId::CIRCLE));
        assert_eq!(d.members(PaneId::VECTOR).collect::<Vec<_>>(), [PaneId::VECTOR, PaneId::DIFFERENTIAL]);
        // The vector diagram's own tab: the differential diagram takes the column and
        // the frequency one below it.
        d.float_tab(PaneId::VECTOR, PaneId::VECTOR, PaneId::DIFFERENTIAL, r);
        assert_eq!(d[PaneId::DIFFERENTIAL].spot, Spot::Edge { edge: Edge::Right, outer: true });
        assert_eq!(d[PaneId::FREQUENCY].spot, Spot::Beside(PaneId::DIFFERENTIAL, Edge::Bottom));
        assert_eq!(d[PaneId::CIRCLE].spot, Spot::Tab(PaneId::DIFFERENTIAL), "the floating tab's place follows");
        assert_eq!((d[PaneId::VECTOR].place, d[PaneId::VECTOR].spot), (Place::Floating, Spot::Tab(PaneId::DIFFERENTIAL)));
        // Redocked (a double-click), the vector diagram is a tab of that group.
        d[PaneId::VECTOR].double_click(Pos2::ZERO);
        assert_eq!(d.host(PaneId::VECTOR), PaneId::DIFFERENTIAL);
    }

    /// Slots split beside one another; a loop of beside places is no
    /// parent; a slot's parent hidden, it is a container of its own.
    #[test]
    fn beside_slots_nest_and_collapse() {
        let mut d = Docks::one_group();
        d.drop_on(PaneId::DIFFERENTIAL, Drop::Beside(Edge::Left), Some(PaneId::FREQUENCY), 200.0);
        let all = |_: PaneId| true;
        assert_eq!(d.parent(PaneId::DIFFERENTIAL, all), Some(PaneId::FREQUENCY));
        assert_eq!(d.parent(PaneId::FREQUENCY, all), Some(PaneId::VECTOR));
        assert_eq!(d.parent(PaneId::VECTOR, all), None);
        assert_eq!(d.parent(PaneId::FREQUENCY, |u| u != PaneId::VECTOR), None, "the group hidden");
        // The frequency diagram leaves: the differential diagram goes beside the group.
        d[PaneId::FREQUENCY].place = Place::Floating;
        d.leave(PaneId::FREQUENCY, all);
        assert_eq!(d[PaneId::DIFFERENTIAL].spot, Spot::Beside(PaneId::VECTOR, Edge::Left));
        d[PaneId::VECTOR].spot = Spot::Beside(PaneId::DIFFERENTIAL, Edge::Top);
        assert_eq!((d.parent(PaneId::VECTOR, all), d.parent(PaneId::DIFFERENTIAL, all)), (None, None), "a loop");
    }

    /// An older two-unit workspace reads into the four.
    #[test]
    fn a_two_unit_workspace_reads_into_four() {
        let mut v = std::collections::HashMap::new();
        for (k, x) in [("Group/Place", "docked"), ("Group/Spot", "tab"), ("Freq/Place", "docked"), ("Freq/Spot", "edge left outer")] {
            v.insert(format!("Workspace/{k}"), x.to_string());
        }
        let mut d = Docks::one_group();
        d.restore_all(&v);
        assert_eq!((d[PaneId::VECTOR].spot, d[PaneId::FREQUENCY].spot), (Spot::Tab(PaneId::FREQUENCY), Spot::Edge { edge: Edge::Left, outer: true }));
        assert_eq!(d.members(PaneId::FREQUENCY).count(), 4);
        let mut w = std::collections::HashMap::new();
        d.store_all(&mut w);
        let mut back = Docks::one_group();
        back.restore_all(&w);
        assert_eq!(back, d);
    }

    /// The create sizes follow the display (#155), clamped so the documents' area keeps its width.
    #[test]
    fn the_create_sizes_follow_the_display_and_leave_the_documents_room() {
        for (dpi, k) in [(96u32, 1.0f32), (120, 1.25), (158, 1.65), (192, 2.0)] {
            crate::dpi::set(dpi);
            let d = Docks::default();
            assert_eq!(d[PaneId::VECTOR].create_size(), Vec2::splat((500.0 * crate::dpi::k()).round()), "{dpi}: 500 on this display");
            assert_eq!(d[PaneId::FREQUENCY].create_size(), Vec2::splat((200.0 * crate::dpi::k()).round()), "{dpi}");
            assert!((crate::dpi::k() - k).abs() < 0.02, "{dpi}");
            assert_eq!(d[PaneId::VECTOR].float_at(Pos2::new(10.0, 80.0)).size(), d[PaneId::VECTOR].create_size(), "{dpi}: the mini-frame");
            // At 1280 wide, two blocks on the right: the second leaves the area its minimum.
            let first = keep_mdi_room(start_extent(d[PaneId::VECTOR].create_size().x, 1280.0), 1280.0, 1);
            let second = keep_mdi_room(start_extent(d[PaneId::DIFFERENTIAL].create_size().x, 1280.0 - first), 1280.0 - first, 0);
            let area = 1280.0 - first - second;
            assert!(area >= crate::dpi::s(MDI_MIN_PT + 6.0) - 1.0, "{dpi}: the area is {area}");
            assert!(second >= crate::dpi::s(CLAMPED_MIN_PT) - 1.0, "{dpi}: the block keeps {second}");
        }
        crate::dpi::set(96);
        // 100 %: nothing is clamped where the area is wide.
        assert_eq!(keep_mdi_room(390.0, 780.0, 0), 390.0);
        // A pane that would squeeze the area is cut, down to its floor.
        crate::dpi::set(158);
        assert_eq!(keep_mdi_room(320.0, 640.0, 0), 640.0 - crate::dpi::s(MDI_MIN_PT + 6.0));
        assert_eq!(keep_mdi_room(320.0, 400.0, 0), crate::dpi::s(CLAMPED_MIN_PT));
        crate::dpi::set(96);
    }

    /// The start-up docking: the vector diagram right first,
    /// the circle one its tab, the differential one right inside it, the frequency one bottom.
    #[test]
    fn the_start_up_layout() {
        let d = Docks::default();
        let right = Spot::Edge { edge: Edge::Right, outer: true };
        assert_eq!((d[PaneId::VECTOR].spot, d[PaneId::VECTOR].order), (right, 0));
        assert_eq!(d[PaneId::CIRCLE].spot, Spot::Tab(PaneId::VECTOR));
        assert_eq!((d[PaneId::DIFFERENTIAL].spot, d[PaneId::DIFFERENTIAL].order), (right, 1));
        assert_eq!((d[PaneId::FREQUENCY].spot, d[PaneId::FREQUENCY].order), (Spot::Edge { edge: Edge::Bottom, outer: true }, 2));
        assert_eq!(d[PaneId::FREQUENCY].create, Vec2::splat(200.0));
    }

    /// Edge drops: an outer one
    /// goes before every pane block, an inner one after them; a group
    /// taking a container takes its place in the list.
    #[test]
    fn edge_blocks_in_docking_order() {
        let mut d = Docks::one_group();
        d.drop_on(PaneId::FREQUENCY, Drop::Edge(Edge::Bottom, true), None, 200.0);
        d.drop_on(PaneId::CIRCLE, Drop::Edge(Edge::Left, false), None, 300.0);
        d.drop_on(PaneId::DIFFERENTIAL, Drop::Edge(Edge::Top, true), None, 150.0);
        let mut by: Vec<PaneId> = PaneId::FIRST.to_vec();
        by.sort_by_key(|&u| d[u].order);
        assert_eq!(by, [PaneId::DIFFERENTIAL, PaneId::FREQUENCY, PaneId::VECTOR, PaneId::CIRCLE], "newest outer outermost, inner innermost");
        let mut v = std::collections::HashMap::new();
        d.store_all(&mut v);
        let mut back = Docks::one_group();
        back.restore_all(&v);
        assert!(PaneId::FIRST.iter().all(|&u| back[u].order == d[u].order));
    }

    /// #156: a removed copy leaves no spot naming it: a copy that was a tab goes alone; a group it headed goes to
    /// the next of its tabs, with its place; a container it held alone goes to the group beside it.
    #[test]
    fn a_removed_copy_hands_on_its_place() {
        let big = Vec2::splat(500.0);
        let c = PaneId { kind: crate::app::Pane::Vector, n: 1 };
        let names_c = |d: &Docks| d.ids().any(|u| matches!(d[u].spot, Spot::Tab(t) | Spot::Beside(t, _) if t == c));
        // A tab of the first one's group.
        let mut d = Docks::default();
        d.add(c, Dockable::new(big, Spot::Tab(PaneId::VECTOR)));
        d.remove(c);
        assert_eq!(d, Docks::default());
        // Heading a floating group (its docked place on the left) with the vector diagram (and the circle one
        // behind it) tabbed in: the vector diagram heads it, floating where it floated, with its docked place and size.
        let mut d = Docks::default();
        let left = Spot::Edge { edge: Edge::Left, outer: true };
        let float = Rect::from_min_size(Pos2::new(123.0, 45.0), Vec2::new(321.0, 234.0));
        let mut head = Dockable::new(big, left);
        (head.place, head.float_rect, head.extent, head.order) = (Place::Floating, Some(float), Some(321.0), -3);
        d.add(c, head);
        d[PaneId::VECTOR].spot = Spot::Tab(c);
        assert_eq!(d.host(PaneId::CIRCLE), c);
        d.remove(c);
        let v = d[PaneId::VECTOR];
        assert_eq!((v.spot, v.place, v.float_rect, v.extent, v.order), (left, Place::Floating, Some(float), Some(321.0), -3));
        assert_eq!((d.host(PaneId::CIRCLE), names_c(&d)), (PaneId::VECTOR, false));
        // Alone on the bottom edge with the frequency diagram beside it: that one takes the container.
        let mut d = Docks::default();
        let bottom = Spot::Edge { edge: Edge::Bottom, outer: true };
        d.add(c, Dockable::new(big, bottom));
        d[PaneId::FREQUENCY].spot = Spot::Beside(c, Edge::Right);
        d.remove(c);
        assert_eq!((d[PaneId::FREQUENCY].spot, names_c(&d), d.ids().count()), (bottom, false, 4));
    }

    /// #155: the smart-docking markers and the five-way group grow with the display (their 100 % sizes are the
    /// constants); a point past the 100 % size but inside the grown marker hits it, at 165 % too (158 dpi).
    #[test]
    fn the_markers_follow_the_display_scale() {
        let client = Rect::from_min_max(Pos2::new(0.0, 100.0), Pos2::new(1000.0, 700.0));
        let host = Rect::from_min_max(Pos2::new(600.0, 100.0), Pos2::new(1000.0, 500.0));
        for dpi in [96, 120, 158, 192] {
            crate::dpi::set(dpi);
            let s = crate::dpi::s;
            let e = edge_markers(client);
            assert_eq!(e[0].0.size(), Vec2::new(s(36.0), s(35.0)), "{dpi}: left");
            assert_eq!(e[2].0.size(), Vec2::new(s(35.0), s(36.0)), "{dpi}: top");
            assert_eq!((e[0].0.left(), e[2].0.top() - client.top()), (s(16.0), s(16.0)), "{dpi}: 16 px in");
            assert_eq!((client.right() - e[1].0.right(), client.bottom() - e[3].0.bottom()), (s(16.0), s(16.0)), "{dpi}: 16 px in, far side");
            // A point 1 px inside the grown marker's far corner hits it; at 100 % that is past the marker.
            let inside = e[0].0.max - Vec2::splat(1.0);
            assert_eq!(hit_marker(&e, inside), Some(Drop::Edge(Edge::Left, true)), "{dpi}: the grown marker is hit");
            assert_eq!(hit_marker(&e, e[0].0.max + Vec2::splat(1.0)), None, "{dpi}: not past it");
            let g = five_way(host, true);
            let all = g.iter().fold(Rect::NOTHING, |u, (r, _)| u.union(*r));
            assert_eq!(all.size(), Vec2::splat(s(110.0)), "{dpi}: the group's square");
            assert_eq!(g[4].0.size(), Vec2::new(s(31.0), s(30.0)), "{dpi}: the centre");
            assert_eq!(hit_marker(&g, g[4].0.center()), Some(Drop::Tab), "{dpi}: the centre is hit");
            assert_eq!(hit_marker(&g, g[0].0.center()), Some(Drop::Beside(Edge::Left)), "{dpi}: a side is hit");
        }
        crate::dpi::set(96);
    }

    /// The floating pane's grab offsets follow the caption's height at every scale: a pane tab pulled out opens its
    /// mini-frame with the outer corner 4 px left of and 27 px above the pane's corner at 100 % (the caption's 20 px
    /// and 7 px of the frame's own), and a caption drag keeps the pointer inside the caption whatever its height.
    #[test]
    fn the_floating_grab_follows_the_caption_height() {
        crate::dpi::set(96);
        assert_eq!(tab_float_grab(), Vec2::new(4.0, 27.0), "100 %: the measured offset");
        for dpi in [96, 120, 144, 158] {
            crate::dpi::set(dpi);
            let cap = pane_caption_h();
            assert_eq!(tab_float_grab(), Vec2::new(4.0, cap + 7.0), "{dpi}");
            assert!(tab_float_grab().y > cap, "{dpi}: the pointer lies below the mini-frame's own title row");
            // A press at the pane's far right and lowest caption row: the grab keeps the pointer under the caption of
            // the floated pane — inside it, whatever the caption's height.
            let mut d = Dockable::new(Vec2::splat(500.0), Spot::Edge { edge: Edge::Right, outer: true });
            let pane = Rect::from_min_size(Pos2::new(800.0, 100.0), Vec2::new(1200.0, 600.0));
            let press = Pos2::new(pane.right() - 3.0, pane.top() + cap - 1.0);
            let reach = crate::dpi::s(DRAG_PX);
            let now = press - Vec2::new(0.0, reach + 1.0);
            assert!(d.drag_detach(press, now, pane, Pos2::ZERO), "{dpi}");
            let r = d.float_rect.unwrap();
            assert_eq!(r.size(), d.create_size(), "{dpi}: the create size, scaled");
            assert_eq!(now.x - r.left(), r.width() - cap, "{dpi}: kept a caption's height from the frame's right edge");
            assert_eq!(now.y - r.top(), cap - 1.0, "{dpi}: the caption row stays under the pointer");
        }
        crate::dpi::set(96);
    }

    /// The MDI chrome's own lengths grow with the display, 100 % unchanged.
    #[test]
    fn the_chrome_lengths_follow_the_display_scale() {
        for (dpi, k) in [(96, 1.0f32), (158, 158.0 / 96.0)] {
            crate::dpi::set(dpi);
            let want = |v: f32| if dpi == 96 { v } else { (v * k).round() };
            assert_eq!(crate::mdi::split(), want(4.0), "{dpi}: the MDI edge's face");
            assert_eq!(crate::mdi::edge_w(), 1.0 + want(4.0), "{dpi}: its line stays 1 px");
            assert_eq!((crate::mdi::zone(), crate::mdi::short()), (want(40.0), want(4.0) - want(2.0)), "{dpi}");
        }
        crate::dpi::set(96);
    }
}
