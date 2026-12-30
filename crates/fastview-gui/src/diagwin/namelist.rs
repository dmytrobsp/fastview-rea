//! A diagram without its values (#586): the framed list of the channels' names in a corner, while the names do not stand at
//! the arrows or the curves (switched off, or left out there for want of room: [`steady`]), and the arrangement of what is in the way of the vector diagram's circle.
//!
//! The list finds its own arrangement. On the vector diagram ([`plan`]) that is the one that leaves the largest circle: how
//! many rows, the two groups under or beside each other, the upper or the lower left corner; the circle moves off the middle
//! where that makes it larger. A list that leaves too small a circle shows fewer rows, with a slider ([`Grid::shown`]).
//! On a plane ([`corners`]) it is at most a third of the plane high, in the first corner where it hides no curve.
//!
//! All this is worked out from sizes alone, and only when one of them changes: the callers keep the answer with what it was
//! worked out from ([`kept`]).

use super::Sample;
use crate::dpi::{font, line, s};
use crate::theme;
use crate::widgets::slimbar::{slim_bar, slim_w, wheel_first};
use crate::widgets::text::{cut_in, mono_bold};
use eframe::egui::{self, pos2, vec2, Align2, Pos2, Rect, Stroke, Vec2};

/// The room between the list, or the scales' frame, and the edges of the vector diagram; of a plane.
pub(crate) const MARGIN: f32 = 12.0;
pub(crate) const PLANE_MARGIN: f32 = 10.0;
/// The list's room at its left and right, over the first and under the last row, the room after a name, between the two
/// groups beside and under each other, and beside the slider.
const PAD: f32 = 10.0;
const PAD_Y: f32 = 7.0;
const COL_GAP: f32 = 14.0;
const BESIDE_GAP: f32 = 8.0;
const UNDER_GAP: f32 = 6.0;
const SLIDER_PAD: f32 = 5.0;
/// A channel's sample with the room to its name.
const SAMPLE_W: f32 = 28.0;
/// The widest name; a longer one is cut.
const NAME_MOST: f32 = 200.0;
/// The rows a list has at least where it need not scroll: three phases stay in one column.
const ROWS_LEAST: usize = 3;
/// The circle's radius that the whole list has to leave: this, or a third of the diagram's height if that is less.
const ROOMY: f32 = 84.0;
/// A circle has its labels while it is no smaller with them than this part of the one without.
const LABELLED_PART: f32 = 0.6;
/// No more than this part of the circle's radius without a list, which may be small itself.
const ROOMY_PART: f32 = 0.8;
/// The least radius beside a list, and beside the scales' frame: under it that one goes.
const RADIUS_LEAST: f32 = 24.0;
/// What a column more costs, what the upper corner is worth and what a row in view is worth, in points of the radius.
const COLUMN_COST: f32 = 1.5;
const UPPER_WORTH: f32 = 4.0;
const ROW_WORTH: f32 = 3.0;
/// What the arrangement there is has over the others, so that two as good do not take turns while a window is dragged.
const STAY_WORTH: f32 = 8.0;

/// The size of the names.
pub(crate) fn text_size(wide: bool) -> f32 {
    font(if wide { 12.5 } else { 11.0 })
}

fn row_height(wide: bool) -> f32 {
    s(if wide { 20.0 } else { 17.0 })
}

/// The room for the longest name, `widest` wide, in a diagram `room` wide.
fn name_room(widest: f32, room: f32) -> f32 {
    widest.min(s(NAME_MOST)).min(room * super::names::SHARE).ceil()
}

/// The names in rows and columns.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Grid {
    /// The names of each group; no empty group.
    groups: Vec<usize>,
    /// The rows of a column; each group goes on in the next column.
    rows: usize,
    /// The groups beside each other, else under each other.
    beside: bool,
    /// The rows of each group in view: fewer than `rows` with a slider.
    shown: usize,
    name_w: f32,
    wide: bool,
}

impl Grid {
    fn columns(&self, group: usize) -> usize {
        self.groups[group].div_ceil(self.rows)
    }

    /// All the columns side by side.
    fn across(&self) -> usize {
        let all = (0..self.groups.len()).map(|g| self.columns(g));
        if self.beside { all.sum() } else { all.max().unwrap_or(0) }
    }

    fn scrolls(&self) -> bool {
        self.shown < self.rows
    }

    /// The rows in view of a group.
    fn rows_of(&self, group: usize) -> usize {
        self.groups[group].min(self.shown)
    }

    fn column_w(&self) -> f32 {
        s(SAMPLE_W) + self.name_w + s(COL_GAP)
    }

    fn size(&self) -> Vec2 {
        let more = (self.groups.len() - 1) as f32;
        let row = row_height(self.wide);
        let w = self.across() as f32 * self.column_w() + 2.0 * s(PAD) - s(COL_GAP) + if self.beside { more * s(BESIDE_GAP) } else { 0.0 } + if self.scrolls() { slim_w() + s(SLIDER_PAD) } else { 0.0 };
        let each = (0..self.groups.len()).map(|g| self.rows_of(g) as f32 * row);
        let h = if self.beside { each.fold(0.0, f32::max) } else { each.sum::<f32>() + more * s(UNDER_GAP) };
        vec2(w, h + 2.0 * s(PAD_Y)).ceil()
    }

    /// The names in view with row `first` on top, by their numbers through all the groups, and where each stands in a list
    /// at `corner`. A shorter group stops at its end.
    fn cells(&self, corner: Pos2, first: usize) -> Vec<(usize, Rect)> {
        let row = row_height(self.wide);
        let mut at = corner + vec2(s(PAD), s(PAD_Y));
        let (mut out, mut before) = (Vec::new(), 0);
        for (g, &n) in self.groups.iter().enumerate() {
            let shown = self.rows_of(g);
            let first = first.min(n.min(self.rows) - shown);
            for k in 0..n {
                let (col, r) = (k / self.rows, k % self.rows);
                if (first..first + shown).contains(&r) {
                    out.push((before + k, Rect::from_min_size(at + vec2(col as f32 * self.column_w(), (r - first) as f32 * row), vec2(s(SAMPLE_W) + self.name_w, row))));
                }
            }
            before += n;
            at += if self.beside { vec2(self.columns(g) as f32 * self.column_w() + s(BESIDE_GAP), 0.0) } else { vec2(0.0, shown as f32 * row + s(UNDER_GAP)) };
        }
        out
    }
}

/// The whole lists of `groups` that may be the best: of the numbers of rows that need the same columns the least alone.
fn whole(groups: &[usize], name_w: f32, wide: bool) -> Vec<Grid> {
    let most = groups.iter().copied().max().unwrap_or(0);
    let mut out: Vec<Grid> = Vec::new();
    for beside in [false, true].into_iter().take(groups.len()) {
        let mut last = Vec::new();
        for rows in ROWS_LEAST.min(most)..=most {
            let columns: Vec<usize> = groups.iter().map(|n| n.div_ceil(rows)).collect();
            if columns != last {
                out.push(Grid { groups: groups.to_vec(), rows, beside, shown: rows, name_w, wide });
                last = columns;
            }
        }
    }
    out
}

/// The list in its place.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct NameList {
    pub rect: Rect,
    grid: Grid,
}

impl NameList {
    pub fn moved(self, by: Vec2) -> NameList {
        NameList { rect: self.rect.translate(by), ..self }
    }

    /// It has a slider: the wheel over it is its own.
    pub fn scrolls(&self) -> bool {
        self.grid.scrolls()
    }
}

/// The circle of a vector diagram.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Circle {
    pub centre: Pos2,
    pub radius: f32,
    /// The angle labels stand outside it.
    pub labels: bool,
}

/// What the arrangement of a vector diagram without values depends on.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Need {
    pub size: Vec2,
    pub wide: bool,
    /// The currents and the voltages listed; none while the names stand at the arrows.
    pub names: [usize; 2],
    /// The widest name, as measured.
    pub widest: f32,
    /// The size of the scales' frame; none without a channel.
    pub scales: Option<Vec2>,
    /// The size of the widest angle label, and the least radius of a circle that keeps its labels.
    pub label: Vec2,
    pub labelled: f32,
    /// The display scale all these are at.
    pub k: f32,
}

/// The arrangement of a vector diagram without values, in an area whose corner is at 0, 0.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Plan {
    pub list: Option<NameList>,
    pub scales: Option<Rect>,
    pub circle: Circle,
}

/// The room between the circle and its labels.
pub(super) const LABEL_GAP: f32 = 6.0;

/// A list tried: the largest circle beside it (with what the one there is has over the others), and that with what else
/// counts.
struct Found {
    score: f32,
    enough: bool,
    radius: f32,
    list: NameList,
}

/// Finds the arrangement for `need`; `before`: the one there was, which stays while another is hardly better.
pub(crate) fn plan(need: &Need, before: Option<&Plan>) -> Plan {
    #[cfg(test)]
    PLANS.with(|n| n.set(n.get() + 1));
    let area = Rect::from_min_size(Pos2::ZERO, need.size.max(Vec2::ZERO));
    let margin = s(MARGIN);
    let inner = area.shrink(margin);
    let scales = need.scales.map(|size| Rect::from_min_size(pos2(inner.right() - size.x, inner.top()).round(), size)).filter(|r| inner.expand(0.5).contains_rect(*r));
    let scales = scales.filter(|r| largest(need, area, &[*r]).radius >= s(RADIUS_LEAST));
    let groups: Vec<usize> = need.names.into_iter().filter(|n| *n > 0).collect();
    // (With other channels it is another list, which has nothing to keep to.)
    let was = before.and_then(|p| p.list.as_ref()).filter(|l| l.grid.groups == groups).map(|l| (Grid { name_w: 0.0, ..l.grid.clone() }, l.rect.top() <= inner.top() + 1.0));
    let stays = |grid: &Grid, upper: bool| if was.as_ref().is_some_and(|w| w.1 == upper && w.0 == Grid { name_w: 0.0, ..grid.clone() }) { s(STAY_WORTH) } else { 0.0 };
    let taken = |list: Option<Rect>| list.into_iter().chain(scales).collect::<Vec<_>>();
    let none = || Plan { list: None, scales, circle: best_circle(need, area, &taken(None)) };
    if groups.is_empty() {
        return none();
    }
    let name_w = name_room(need.widest, area.width());
    // The best of `grids` in either corner by its circle's radius and what else counts.
    let best = |grids: Vec<Grid>, worth: &dyn Fn(&Grid) -> f32| {
        let mut out: Option<Found> = None;
        for grid in grids {
            let size = grid.size();
            for upper in [true, false] {
                let rect = Rect::from_min_size(pos2(inner.left(), if upper { inner.top() } else { inner.bottom() - size.y }).round(), size);
                let stay = stays(&grid, upper);
                // Another than the one there is needs a little more room than it takes.
                let more = if was.is_some() && stay == 0.0 { s(STAY_WORTH) } else { 0.0 };
                if !inner.expand(0.5).contains_rect(rect.expand2(vec2(more, more) / 2.0).translate(vec2(more, if upper { more } else { -more }) / 2.0)) || scales.is_some_and(|q| q.expand(s(8.0) + more).intersects(rect)) {
                    continue;
                }
                let size = largest(need, area, &taken(Some(rect)));
                let score = size.worth + worth(&grid) + if upper { s(UPPER_WORTH) } else { 0.0 } + stay;
                if out.as_ref().is_none_or(|o| score > o.score) {
                    out = Some(Found { score, enough: size.radius >= s(RADIUS_LEAST), radius: size.worth + stay, list: NameList { rect, grid: grid.clone() } });
                }
            }
        }
        out
    };
    let columns = |g: &Grid| -s(COLUMN_COST) * g.across() as f32;
    let all = best(whole(&groups, name_w, need.wide), &columns);
    let roomy = s(ROOMY).min(area.height() / 3.0).min(ROOMY_PART * largest(need, area, &taken(None)).worth);
    let found = if all.as_ref().is_some_and(|a| a.radius >= roomy) {
        all
    } else {
        // Fewer rows, each group in one column; both scroll together. Under three of them only where the
        // circle would be half of that still.
        let rows = groups.iter().copied().max().unwrap_or(0);
        let fewer = |shown: std::ops::Range<usize>| {
            let some = shown.flat_map(|shown| [false, true].into_iter().take(groups.len()).map(move |beside| (shown, beside)));
            best(some.map(|(shown, beside)| Grid { groups: groups.clone(), rows, beside, shown, name_w, wide: need.wide }).collect(), &|g| s(ROW_WORTH) * g.shown as f32)
        };
        let larger = |a: Option<Found>, b: Option<Found>| match (a, b) {
            (Some(a), Some(b)) => Some(if b.radius > a.radius { b } else { a }),
            (a, b) => a.or(b),
        };
        match larger(all, fewer(ROWS_LEAST..rows)) {
            Some(f) if f.radius >= roomy / 2.0 => Some(f),
            f => larger(f, fewer(1..rows.min(ROWS_LEAST))),
        }
    };
    match found.filter(|f| f.enough) {
        Some(Found { list, .. }) => Plan { circle: best_circle(need, area, &taken(Some(list.rect))), list: Some(list), scales },
        None => none(),
    }
}

/// The rooms of a circle in `area`: with its angle labels, and without them.
fn rooms(need: &Need, area: Rect) -> [Room; 2] {
    let gap = s(LABEL_GAP);
    let air = s(8.0).min(area.height() * 0.06);
    let labels = Room { area, side: need.label + Vec2::splat(gap + air), gap: need.label.y + gap + s(3.0), bar: Some((gap + need.label.x + s(3.0), need.label.y / 2.0 + s(2.0))) };
    [labels, Room { area, side: Vec2::splat(s(4.0)), gap: s(6.0), bar: None }]
}

/// How large a circle can be.
#[derive(Clone, Copy)]
struct Size {
    radius: f32,
    labels: bool,
    /// The radius for comparing two: it grows evenly also where the labels come and go.
    worth: f32,
}

/// The size of the largest circle in `area` clear of `taken`: with its labels, unless they cost it too much.
fn largest(need: &Need, area: Rect, taken: &[Rect]) -> Size {
    let [with, without] = rooms(need, area).map(|r| r.most(taken));
    let least = LABELLED_PART * without;
    if with >= need.labelled.max(least) { Size { radius: with, labels: true, worth: with } } else { Size { radius: without, labels: false, worth: least.max(with.min(need.labelled)) } }
}

fn best_circle(need: &Need, area: Rect, taken: &[Rect]) -> Circle {
    let labels = largest(need, area, taken).labels;
    let (centre, radius) = rooms(need, area)[usize::from(!labels)].best(taken);
    Circle { centre, radius, labels }
}

/// Where a circle may lie.
struct Room {
    area: Rect,
    /// What it keeps from the area's edges, left and right, over and under it.
    side: Vec2,
    /// What it keeps from what is in its way.
    gap: f32,
    /// How far the labels at its left and right reach past it, and half their height.
    bar: Option<(f32, f32)>,
}

/// What the largest circle gives up for a place nearer to the middle: else it would run into a corner for a hair.
const SLACK: f32 = 2.0;

impl Room {
    /// The radius of the largest circle clear of `taken`.
    fn most(&self, taken: &[Rect]) -> f32 {
        let half = self.area.size() / 2.0 - self.side;
        let (mut lo, mut hi) = (0.0, half.x.min(half.y));
        let fits = |r: f32| Centres::of(self, r, taken).is_some_and(|c| c.any());
        if hi <= 0.0 || !fits(0.0) {
            return 0.0;
        }
        if fits(hi) {
            return hi;
        }
        while hi - lo > 2e-3 {
            let r = (lo + hi) / 2.0;
            if fits(r) { lo = r } else { hi = r }
        }
        lo
    }

    /// The circle clear of `taken` that is nearest to the middle of the area of those smaller than the largest by [`SLACK`]
    /// at most: its centre and radius.
    fn best(&self, taken: &[Rect]) -> (Pos2, f32) {
        let at = Centres::of(self, (self.most(taken) - s(SLACK)).max(0.0), taken).and_then(|c| c.nearest());
        at.map_or((self.area.center(), 0.0), |c| (c, self.radius(c, taken).max(0.0)))
    }

    /// The largest radius about `c`.
    fn radius(&self, c: Pos2, taken: &[Rect]) -> f32 {
        let edges = (c - self.area.min - self.side).min(self.area.max - c - self.side);
        taken.iter().fold(edges.x.min(edges.y), |r, q| {
            let bar = self.bar.filter(|(_, tall)| (q.top() - c.y).max(c.y - q.bottom()) < *tall - 0.01).map_or(f32::INFINITY, |(reach, _)| (q.left() - c.x).max(c.x - q.right()) - reach);
            r.min(q.distance_to_pos(c) - self.gap).min(bar)
        })
    }
}

/// Where the centre of a circle of one radius may lie: a rectangle without a few convex shapes, one or two round each frame
/// at the area's edges.
struct Centres<'a> {
    within: Rect,
    /// The middle of the area, or the nearest place to it in the rectangle.
    mid: Pos2,
    taken: &'a [Rect],
    /// How far off a frame the centre is at least, and off its rows and its columns for the labels' sake.
    round: f32,
    bar: Option<Vec2>,
}

impl<'a> Centres<'a> {
    /// For a circle of radius `r`; none when it is too large for the area alone.
    fn of(room: &Room, r: f32, taken: &'a [Rect]) -> Option<Centres<'a>> {
        let off = room.side + Vec2::splat(r);
        let (min, max) = (room.area.min + off, room.area.max - off);
        (max.x - min.x > -1e-3 && max.y - min.y > -1e-3).then(|| {
            let within = Rect::from_min_max(min, max.max(min));
            Centres { within, mid: within.clamp(room.area.center()), taken, round: r + room.gap, bar: room.bar.map(|(reach, tall)| vec2(r + reach, tall)) }
        })
    }

    /// Of `from..=to` along the line at `at` (`column`: along the column) the place nearest to `want` that no frame takes.
    fn along(&self, at: f32, column: bool, (from, to): (f32, f32), want: f32) -> Option<f32> {
        // What each frame takes of the line. (One that touches a shape is free of it.)
        let mut cuts = [(f32::NAN, f32::NAN); 4];
        for (k, q) in self.taken.iter().take(2).enumerate() {
            let (start, end, low, high) = if column { (q.top(), q.bottom(), q.left(), q.right()) } else { (q.left(), q.right(), q.top(), q.bottom()) };
            let away = (low - at).max(at - high).max(0.0);
            if away < self.round - 1e-3 {
                let half = (self.round * self.round - away * away).sqrt();
                cuts[2 * k] = (start - half, end + half);
            }
            if let Some(b) = self.bar {
                let (by, across) = if column { (b.y, b.x) } else { (b.x, b.y) };
                if away < across - 1e-3 {
                    cuts[2 * k + 1] = (start - by, end + by);
                }
            }
        }
        // (No comparison holds with a cut that is not there.)
        let free = |x: f32| x >= from && x <= to && !cuts.iter().any(|c| x > c.0 && x < c.1);
        let mut best: Option<f32> = None;
        for x in [want, from, to].into_iter().chain(cuts.iter().flat_map(|c| [c.0, c.1])) {
            if free(x) && best.is_none_or(|b| (x - want).abs() < (b - want).abs()) {
                best = Some(x);
            }
        }
        best
    }

    fn row(&self, y: f32) -> Option<Pos2> {
        self.along(y, false, (self.within.left(), self.within.right()), self.mid.x).map(|x| pos2(x, y))
    }

    fn column(&self, x: f32) -> Option<Pos2> {
        self.along(x, true, (self.within.top(), self.within.bottom()), self.mid.y).map(|y| pos2(x, y))
    }

    /// The nearest free places on the rectangle's border.
    fn border(&self) -> [Option<Pos2>; 4] {
        let b = self.within;
        [self.row(b.top()), self.row(b.bottom()), self.column(b.left()), self.column(b.right())]
    }

    /// Whether there is a place at all. The shapes lie round frames at the area's edges, so what they leave always reaches the
    /// rectangle's border.
    fn any(&self) -> bool {
        self.border().iter().any(Option::is_some)
    }

    /// The place nearest to the middle: from the border, and from the shapes' own borders, it is moved towards the middle
    /// along the lines and the columns.
    fn nearest(&self) -> Option<Pos2> {
        let mid = self.mid;
        let mut places: Vec<Pos2> = self.border().into_iter().chain([self.row(mid.y), self.column(mid.x)]).flatten().collect();
        for q in self.taken {
            let on = q.clamp(mid);
            if on != mid {
                let p = self.within.clamp(on + (mid - on).normalized() * self.round);
                places.extend([self.row(p.y), self.column(p.x)].into_iter().flatten());
            }
        }
        for p in &mut places {
            for _ in 0..3 {
                *p = self.column(p.x).unwrap_or(*p);
                *p = self.row(p.y).unwrap_or(*p);
            }
        }
        places.into_iter().min_by(|p, q| p.distance_sq(mid).total_cmp(&q.distance_sq(mid)))
    }
}

/// The list of `n` names, the widest `widest` wide, in each corner of a plane's grid `frame`, the preferred one first: the
/// upper left on the circle diagram, the lower right on the differential one (`diff`), there over the axis' name and numbers,
/// which begin at `axis`. At most a third of the grid is its height; what does not fit its width scrolls. None where even
/// three rows have no room.
pub(crate) fn corners(frame: Rect, n: usize, widest: f32, wide: bool, diff: bool, axis: f32) -> Vec<NameList> {
    let inner = frame.shrink(s(PLANE_MARGIN));
    if n == 0 || inner.width() <= 0.0 || inner.height() <= 0.0 {
        return Vec::new();
    }
    let third = (frame.height() / 3.0 - 2.0 * s(PAD_Y)) / row_height(wide);
    let most = (third.floor().max(0.0) as usize).max(ROWS_LEAST.min(n)).min(n);
    let grid = |rows: usize, shown: usize| Grid { groups: vec![n], rows, beside: false, shown, name_w: name_room(widest, frame.width()), wide };
    // The columns that takes, then as few rows as they need; as many as fit side by side, the rest scrolls.
    let fits = |g: &Grid| g.size().x <= inner.width() + 0.5;
    let whole = n.div_ceil(n.div_ceil(most)).max(ROWS_LEAST.min(n));
    let grid = (whole..=n).map(|rows| grid(rows, rows.min(most))).find(fits);
    let Some(grid) = grid.filter(|g| g.size().y <= inner.height() + 0.5) else { return Vec::new() };
    let size = grid.size();
    let foot = if diff && axis - s(4.0) - size.y >= inner.top() { inner.bottom().min(axis - s(4.0)) } else { inner.bottom() };
    let (left, right) = (inner.left(), inner.right() - size.x);
    let (upper, lower) = (inner.top(), inner.bottom() - size.y);
    let (tl, tr, bl, br) = (pos2(left, upper), pos2(right, upper), pos2(left, lower), pos2(right, foot - size.y));
    let order = if diff { [br, tr, tl, bl] } else { [tl, tr, bl, br] };
    order.map(|at| NameList { rect: Rect::from_min_size(at.round(), size), grid: grid.clone() }).to_vec()
}

/// How much of the lines `runs` a list at `rect` would hide: the pieces of them that cross it.
pub(crate) fn hidden<'a>(rect: Rect, runs: impl Iterator<Item = &'a [Pos2]>) -> usize {
    let r = rect.expand(s(6.0));
    runs.map(|run| if let [one] = run { usize::from(r.contains(*one)) } else { run.windows(2).filter(|w| crosses(w[0], w[1], r)).count() }).sum()
}

/// Whether the line through the points of `run` has a point in `r`.
pub(crate) fn meets(r: Rect, run: &[Pos2]) -> bool {
    run.iter().any(|p| r.contains(*p)) || run.windows(2).any(|w| crosses(w[0], w[1], r))
}

/// Whether the line from `a` to `b` has a point in `r`.
fn crosses(a: Pos2, b: Pos2, r: Rect) -> bool {
    let d = b - a;
    let (mut from, mut to) = (0.0f32, 1.0f32);
    for (at, step, low, high) in [(a.x, d.x, r.left(), r.right()), (a.y, d.y, r.top(), r.bottom())] {
        if step == 0.0 {
            if at < low || at > high {
                return false;
            }
            continue;
        }
        let (t, u) = ((low - at) / step, (high - at) / step);
        (from, to) = (from.max(t.min(u)), to.min(t.max(u)));
    }
    from <= to
}

/// What `make` gives for `need` and for what it gave before, kept under `id` until `need` is another.
pub(crate) fn kept<N: Clone + PartialEq + Send + Sync + 'static, T: Clone + Send + Sync + 'static>(ctx: &egui::Context, id: egui::Id, need: N, make: impl FnOnce(&N, Option<&T>) -> T) -> T {
    let before = ctx.data(|d| d.get_temp::<(N, T)>(id));
    if let Some((_, out)) = before.as_ref().filter(|b| b.0 == need) {
        return out.clone();
    }
    let out = make(&need, before.as_ref().map(|b| &b.1));
    ctx.data_mut(|d| d.insert_temp(id, (need, out.clone())));
    out
}

/// Forgets what [`kept`] has under `id`, of the same types.
pub(crate) fn forget<N: Clone + Send + Sync + 'static, T: Clone + Send + Sync + 'static>(ctx: &egui::Context, id: egui::Id) {
    ctx.data_mut(|d| d.remove::<(N, T)>(id));
}

/// A yes or no that depends on what it was: `now` is asked with the last answer under `id`, at first with no.
pub(crate) fn steady(ctx: &egui::Context, id: egui::Id, now: impl FnOnce(bool) -> bool) -> bool {
    let was = ctx.data(|d| d.get_temp::<bool>(id)).unwrap_or(false);
    let is = now(was);
    ctx.data_mut(|d| d.insert_temp(id, is));
    is
}

/// A frame as a button's, on the window's ground.
pub(crate) fn frame(p: &egui::Painter, r: Rect) {
    p.rect(r.shrink(0.5), s(theme::RADIUS), theme::WINDOW, Stroke::new(line(1.0), theme::BORDER));
}

/// Paints the list with `names`, all its groups' one after the other, and follows its slider and the wheel over it. It takes
/// no click.
pub(crate) fn show(ui: &egui::Ui, id: egui::Id, list: &NameList, names: &[(Sample, String)]) {
    let (r, g, ctx) = (list.rect, &list.grid, ui.ctx());
    let p = ui.painter().with_clip_rect(r.intersect(ui.clip_rect()));
    frame(&p, r);
    let mut first = 0;
    if g.scrolls() {
        first = ui.data(|d| d.get_temp::<usize>(id)).unwrap_or(0).min(g.rows - g.shown);
        first = wheel_first(ui, id.with("wheel"), r, first, g.shown, g.rows, 1).unwrap_or(first);
        let track = Rect::from_min_max(pos2(r.right() - s(SLIDER_PAD) - slim_w(), r.top() + s(6.0)), pos2(r.right() - s(SLIDER_PAD), r.bottom() - s(6.0)));
        first = slim_bar(ui, id.with("bar"), track, first, g.shown, g.rows).unwrap_or(first);
        ui.data_mut(|d| d.insert_temp(id, first));
    }
    let bold = mono_bold(ctx, text_size(g.wide));
    for (k, at) in g.cells(r.min, first) {
        let Some((sample, name)) = names.get(k) else { continue };
        let cy = at.center().y.floor();
        sample.paint(&p, pos2(at.left(), cy));
        let (text, cut) = cut_in(ctx, name, &bold, g.name_w);
        p.text(pos2(at.left() + s(SAMPLE_W), cy), Align2::LEFT_CENTER, text, bold.clone(), theme::TEXT);
        if cut {
            let resp = ui.interact(at, id.with(("name", k)), egui::Sense::hover());
            crate::tips::pointer_tip(ui, &resp, "", name, false);
        }
    }
}

#[cfg(test)]
thread_local! {
    /// How often [`plan`] ran.
    pub(crate) static PLANS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
#[path = "namelist_tests.rs"]
mod tests;
