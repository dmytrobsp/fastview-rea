//! Pure model of the diagram windows:
//! the circle / differential plane's zoom-pan state and scale,
//! the characteristic palette, diagram eligibility
//! by unit, the context-menu contents
//! (circle / differential / vector / frequency) and the vector / frequency layout rules.
//! Painting lives in `diagram_ui.rs`.

use crate::i18n::tr;
use crate::popmenu::{Entry, Mark, MenuImage};

/// Grid cell of the circle / differential plane on the screen: `LOGPIXELSX · scale / 5`
/// (scale 1), the system DPI's (#35): 19 px at 96 dpi, 24 at 120, 28 at 144.
pub fn cell_px() -> i32 {
    crate::dpi::dpi() as i32 / 5
}

/// Pixel extent of the shown characteristics above which zoom-in is refused
///  and above which painting resets the zoom to 1.
pub const ZOOM_IN_LIMIT_PX: f64 = 400.0;
pub const ZOOM_RESET_PX: f64 = 800.0;

/// The farthest a drag-drawn rectangle zooms (#424): well inside where f32 pixel positions and i32 pans stay exact.
pub const ZOOM_MAX: f64 = 1.0e4;

/// A characteristic's colours: operate frame, reset frame, fill and the
/// grid check box's interior, by `index mod 9`. The index is the
/// characteristic's ordinal among its plane's ones in the
/// block, as the `.fvb` loader counts them.
pub const CHAR_PALETTE: [[(u8, u8, u8); 4]; 9] = [
    [(1, 37, 255), (88, 112, 253), (25, 245, 253), (210, 253, 255)],
    [(202, 1, 252), (225, 119, 251), (202, 1, 252), (254, 205, 254)],
    [(34, 177, 76), (50, 230, 29), (34, 177, 76), (212, 240, 220)],
    [(254, 0, 0), (254, 159, 159), (252, 66, 101), (254, 208, 216)],
    [(0, 162, 232), (153, 217, 234), (0, 162, 232), (153, 217, 234)],
    [(163, 73, 164), (200, 191, 231), (163, 73, 164), (237, 219, 237)],
    [(63, 72, 204), (112, 146, 190), (63, 72, 204), (217, 219, 245)],
    [(163, 73, 164), (255, 201, 14), (163, 73, 164), (255, 201, 14)],
    [(136, 0, 21), (185, 122, 87), (136, 0, 21), (232, 205, 209)],
];

/// Alpha of the operate-region fill: one GDI+ rectangle fill at 50/255
/// per visible characteristic, clipped to its operate region;
/// overlapping characteristics stack, last → first.
pub const FILL_ALPHA: u8 = 50;

/// A channel pair of the circle diagram (R | X) or of the
/// differential diagram (Iдиф | Iгальм, kept in the order its texts
/// show them): two channel names and the «enabled» flag
/// toggled from the «Канали» submenu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChanPair {
    pub a: String,
    pub b: String,
    pub on: bool,
}

impl ChanPair {
    pub fn new(a: impl Into<String>, b: impl Into<String>) -> ChanPair {
        ChanPair { a: a.into(), b: b.into(), on: true }
    }

    /// Menu text: «a | b».
    pub fn menu_label(&self) -> String {
        format!("{} | {}", self.a, self.b)
    }

    /// Legend text: the two names joined by one space.
    pub fn legend_label(&self) -> String {
        format!("{} {}", self.a, self.b)
    }
}

// ---- eligibility by unit -------------------------------------------------

/// Vector diagram (the channel menu's vector item's enable rule and the pane's channel list): units
/// "A", "V", «ном» (a formula's unit is now spelled "nom", the old spelling still counts) or none.
pub fn vector_unit_ok(unit: &str) -> bool {
    // not translated: the unit spellings a record or formula carries
    ["A", "V"].iter().any(|u| unit.eq_ignore_ascii_case(u)) || matches!(unit.to_lowercase().as_str(), "ном" | "nom") || unit.is_empty()
}

/// Circle-diagram flag of the oscillogram's channel menu (its enable rule):
/// "Ohm", "W", "VA" or "var".
pub fn circle_flag_unit_ok(unit: &str) -> bool {
    ["Ohm", "W", "VA", "var"].iter().any(|u| unit.eq_ignore_ascii_case(u))
}

/// The circle pane's channel list, «Показати всі» and the attach-time clear:
/// "Ohm" or "VA" only.
pub fn circle_pane_unit_ok(unit: &str) -> bool {
    ["Ohm", "VA"].iter().any(|u| unit.eq_ignore_ascii_case(u))
}

/// A circle-diagram locus is on the impedance scale when its unit is "Ohm",
/// else on the power scale.
pub fn is_ohm(unit: &str) -> bool {
    unit == "Ohm"
}

// ---- circle / differential plane ----------------------------------------

/// Zoom and pan of a circle / differential window (zoom `z`, pans `ox`,
/// `oy` in grid cells; `oy` positive moves the origin down,
/// `ox` positive right).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlaneView {
    pub z: f64,
    pub ox: i32,
    pub oy: i32,
    /// The differential window's one-shot initial pan to the lower left,
    /// done after its first paint.
    pub initial_pending: bool,
    /// Where a scroll command left each bar's thumb, x then y (#279): a
    /// scroll command sets the thumb to the command's value
    /// itself while the view pans by whole cells, and only a repaint of the
    /// bars from the pan (a zoom, a wheel or button pan) puts it
    /// back where the pan says.
    pub thumb: [Option<i32>; 2],
    /// The view a zoom rectangle left (#424): its own scale and centre instead of the round ones `z` gives.
    pub fit: Option<Fit>,
}

impl Default for PlaneView {
    fn default() -> Self {
        PlaneView { z: 1.0, ox: 0, oy: 0, initial_pending: false, thumb: [None; 2], fit: None }
    }
}

/// A plane zoomed to a drawn rectangle (#424): the rectangle's exact scale, which need not be a round one, and its exact
/// centre. `z` then only sizes the scroll bars and the pan limits.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fit {
    /// Units per grid cell, Ω then power; 0 for a scale that had nothing to show when the rectangle was drawn (it then
    /// takes the round scale at `mag`).
    pub upc: [f64; 2],
    /// The magnification the fitted scales have reached: the round zoom the first rectangle started from times every
    /// factor and wheel step since (not raised for the pan limits, as `z` may be). A scale left at 0 shows the round
    /// scale of this zoom, so it grows with the Ω one.
    pub mag: f64,
    /// The origin's place beyond the whole-cell pans `ox`, `oy`, in cells.
    pub sub: [f64; 2],
}

/// The scale of one paint: grid cell, the number of cells from
/// the centre to the nearer edge, and per scale (`[0]` Ω, `[1]` power) the
/// units per cell and pixels per unit (`None` when the extent is 0: there
/// is no scale then, and nothing but the grid is drawn).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlaneScale {
    pub cell: i32,
    pub cells: i32,
    pub upc: [f64; 2],
    pub ppu: [Option<f64>; 2],
    /// The cell in points (`cell` device px / s) and the whole cells from
    /// the centre to each side, x and y, counted in device px.
    pub cell_pt: f32,
    pub half_cells: (i32, i32),
}

/// One significant digit, rounded up, sign kept.
pub fn nice_up(v: f64) -> f64 {
    if v == 0.0 || !v.is_finite() {
        return 0.0;
    }
    let p = 10f64.powf(v.abs().log10().floor());
    let r = (v.abs() / p).ceil() * p;
    if v < 0.0 {
        -r
    } else {
        r
    }
}

/// `cells = round(min(w/2, h/2)) / cell` (integer division) and
/// `upc = nice(max / (z · cells))` for both scales.
pub fn plane_scale(w: i32, h: i32, z: f64, max: [f64; 2]) -> PlaneScale {
    plane_scale_s(w, h, z, max, 1.0)
}

/// [`plane_scale`] on a device `s` times the screen's (a printout): the
/// cell is ⌊LOGPIXELSX·s/5⌋ device px with the screen's (system) dpi
/// (on the differential plane too), the halves and
/// the cells counted in device px; `w`, `h` and the pixels per unit in
/// points.
pub fn plane_scale_s(w: i32, h: i32, z: f64, max: [f64; 2], s: f32) -> PlaneScale {
    let cell = if s == 1.0 { cell_px() } else { (crate::dpi::dpi() as f32 * s / 5.0).floor() as i32 };
    let (wd, hd) = if s == 1.0 { (w, h) } else { ((w as f32 * s).floor() as i32, (h as f32 * s).floor() as i32) };
    let cells = ((wd / 2).min(hd / 2)) / cell;
    let upc = max.map(|m| if cells > 0 { nice_up(m / (z * f64::from(cells))) } else { 0.0 });
    let cell_pt = cell as f32 / s;
    let ppu = upc.map(|u| (u > 0.0).then(|| f64::from(cell_pt) / u));
    PlaneScale { cell, cells, upc, ppu, cell_pt, half_cells: ((wd / 2) / cell, (hd / 2) / cell) }
}

/// The scale a plane's zoom follows (#431), given each scale's extent or units per cell (Ω, power): the Ω one (0)
/// while the plane has it, else the power one (1) — a circle plane that shows only power loci and characteristics.
pub fn zoom_scale(v: [f64; 2]) -> usize {
    if v[0] > 0.0 {
        0
    } else {
        1
    }
}

/// The pan limit of one axis: `round((span / cell) · z / 2)`
/// with the plot rect's width (x) or height (y). A zoomed view may pan
/// further, over the unzoomed view's area ([`pan_limits`]).
pub fn max_pan(span: i32, z: f64) -> i32 {
    (f64::from(span / cell_px()) * z * 0.5).round() as i32
}

/// What the unzoomed view of a plane (z = 1, no scroll bars) could show (diff-pan, 0.9.0): each scale's units per cell
/// (Ω, then the circle's power / V / A one), and per axis its farthest edge from the plot's centre, in its own cells —
/// the pan limit plus the frame's half cells.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Unzoomed {
    pub upc: [f64; 2],
    pub far: [f64; 2],
}

impl Unzoomed {
    /// From the bar-less plot rect `w` × `h`, its pan spans and the extents `max`, on a device `s` times the screen's.
    pub fn of(w: i32, h: i32, spans: (i32, i32), max: [f64; 2], s: f32) -> Unzoomed {
        let sc = plane_scale_s(w, h, 1.0, max, s);
        Unzoomed { upc: sc.upc, far: [f64::from(max_pan(spans.0, 1.0) + sc.half_cells.0), f64::from(max_pan(spans.1, 1.0) + sc.half_cells.1)] }
    }
}

/// The pan limits of a view at zoom `z` with the scale `sc` of its paint, x then y. Up to z = 1 the plain
/// [`max_pan`]. Past it (diff-pan, 0.9.0) at least that, and as far as the view's frame edge needs to reach the farthest
/// edge the unzoomed view could show: `⌈m · far − half + ½⌉` with `m` the real magnification, the unzoomed view's units
/// per cell over this one's (not `z`: a round step can shrink a cell more than the zoom grows, and a rectangle's view
/// keeps its own scale), the largest over the scales that have one in both views (the circle's two scales take their
/// round steps apart, and the content of either must come back into view), `half` this frame's whole half cells and
/// the ½ for the origin's place below a cell. So a
/// zoomed view reaches at least the unzoomed area on every scale, up to about a cell more on the one that stepped most.
/// The plain `n · z / 2` alone would keep a zoomed view's centre among the unzoomed view's centres, and a view pushed
/// to the limit — the differential plane's initial one — would have a far half view a zoomed one could never reach.
/// Without a scale (no extents) the plain [`max_pan`].
pub fn pan_limits(z: f64, spans: (i32, i32), sc: &PlaneScale, unzoomed: Option<Unzoomed>) -> (i32, i32) {
    let base = (max_pan(spans.0, z), max_pan(spans.1, z));
    let ok = |u: f64| u > 0.0 && u.is_finite();
    let Some(u) = unzoomed.filter(|_| z > 1.0) else { return base };
    let Some(m) = (0..2).filter(|&k| ok(u.upc[k]) && ok(sc.upc[k])).map(|k| u.upc[k] / sc.upc[k]).reduce(f64::max) else { return base };
    let need = |k: usize, half: i32| (m * u.far[k] - f64::from(half) + 0.5 - 1e-9).ceil().clamp(0.0, f64::from(i32::MAX)) as i32;
    (base.0.max(need(0, sc.half_cells.0)), base.1.max(need(1, sc.half_cells.1)))
}

/// What a wheel notch does: exactly Ctrl zooms ×1.5 / ×⅔,
/// exactly Shift pans x by 2 cells, anything else pans y by 2 (notch up = +2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WheelAct {
    Zoom(bool),
    PanX(i32),
    PanY(i32),
}

pub fn wheel_action(up: bool, ctrl: bool, shift: bool) -> WheelAct {
    let step = if up { 2 } else { -2 };
    match (ctrl, shift) {
        (true, false) => WheelAct::Zoom(up),
        (false, true) => WheelAct::PanX(step),
        _ => WheelAct::PanY(step),
    }
}

/// The least zoom whose pan limit ([`max_pan`], round(n · z / 2) with n the cells across `span`) reaches the pan `v`
/// (in cells, rounded to whole ones); [`pan_limits`] never gives less.
fn reach(span: i32, v: f64) -> f64 {
    let n = span / cell_px();
    if n > 0 { 2.0 * v.round().abs() / f64::from(n) } else { 0.0 }
}

/// An origin offset in cells split into whole-cell pans and the rest below a cell.
fn split(at: [f64; 2]) -> ([i32; 2], [f64; 2]) {
    let whole = at.map(|v| v.round().clamp(f64::from(i32::MIN), f64::from(i32::MAX)));
    ([whole[0] as i32, whole[1] as i32], [at[0] - whole[0], at[1] - whole[1]])
}

impl PlaneView {
    /// The scale of one paint ([`plane_scale_s`]), with the units per cell a zoom rectangle left in place of the round
    /// ones.
    pub fn scale(&self, w: i32, h: i32, max: [f64; 2], s: f32) -> PlaneScale {
        let Some(f) = self.fit else { return plane_scale_s(w, h, self.z, max, s) };
        let mut sc = plane_scale_s(w, h, f.mag, max, s);
        if sc.cells > 0 {
            for k in 0..2 {
                if f.upc[k] > 0.0 {
                    sc.upc[k] = f.upc[k];
                    sc.ppu[k] = Some(f64::from(sc.cell_pt) / f.upc[k]);
                }
            }
        }
        sc
    }

    /// The origin's offset from the plot's centre in cells, x right and y down: the pans and what a zoom rectangle
    /// added below a cell.
    pub fn origin_cells(&self) -> [f64; 2] {
        let sub = self.fit.map_or([0.0; 2], |f| f.sub);
        [f64::from(self.ox) + sub[0], f64::from(self.oy) + sub[1]]
    }

    /// Pan one axis by `delta` cells, refused when `|o + delta| > limit`.
    pub fn pan(&mut self, x_axis: bool, delta: i32, limit: i32) -> bool {
        let o = if x_axis { &mut self.ox } else { &mut self.oy };
        if o.saturating_add(delta).saturating_abs() > limit {
            return false;
        }
        *o += delta;
        self.thumb = [None; 2];
        true
    }

    /// The thumb's position on one axis: where the last scroll command put it,
    /// else the pan's ([`scroll_pos`]).
    pub fn thumb_pos(&self, x_axis: bool, limit: i32, m: i32) -> i32 {
        self.thumb[usize::from(!x_axis)].unwrap_or_else(|| scroll_pos(if x_axis { self.ox } else { self.oy }, limit, m))
    }

    /// A scroll command's value on one axis: the
    /// thumb is set to it and the pan follows by whole cells (none at `z ≤ 1`).
    pub fn scroll_to(&mut self, x_axis: bool, pos: i32, limit: i32, m: i32) {
        let o = if self.z <= 1.0 { 0 } else { pan_from_scroll(pos, limit, m) };
        if x_axis {
            self.ox = o;
        } else {
            self.oy = o;
        }
        self.thumb[usize::from(!x_axis)] = Some(pos);
    }

    /// Zoom ×1.5 (in) or ×0.666… (out, as a double) about the
    /// origin, either way only when the gate allows it
    /// (on both planes): the pixels per unit of the zoom's scale ([`zoom_scale`]: Ω, or power on a plane without an Ω
    /// scale) at the current zoom (`ppu_at(z)`), scaled by z′ / z, times the
    /// larger characteristic extent stays under 400 px — an empty plane has
    /// no finite scale and refuses both; at `z′ ≤ 1` the pans reset to 0.
    ///
    /// The 400 px gate is scaled by `k` (the display scale on screen, 1 on paper).
    ///
    /// From a view a zoom rectangle left (#424) the step is the same factor on its own scale (no snapping to a round
    /// one), about the plot's centre (the whole origin offset scales with it, so what is in the middle stays there):
    /// ×1.5 in without the 400 px gate (such a view is usually past it already, and the plot is clipped; the
    /// controller's ruling), refused only past the zoom ceiling; ⅔ out, never refused, back to the round view with the
    /// pans reset once `z` comes to 1 or below. `spans` are the pan spans (`z` grows where the pan limits must reach
    /// the new pans).
    pub fn zoom(&mut self, zoom_in: bool, char_max: f64, ppu_at: impl Fn(f64) -> Option<f64>, k: f64, spans: (i32, i32)) -> bool {
        if let Some(mut f) = self.fit {
            let m = if zoom_in { 1.5 } else { 0.6666666666666666 };
            if !zoom_in && self.z * m <= 1.0 {
                (self.z, self.fit, self.ox, self.oy, self.thumb) = (self.z * m, None, 0, 0, [None; 2]);
                return true;
            }
            let o = self.origin_cells();
            let at = o.map(|v| v * m);
            let z = (self.z * m).max(reach(spans.0, at[0])).max(reach(spans.1, at[1]));
            if z > ZOOM_MAX {
                return false;
            }
            let (whole, sub) = split(at);
            self.z = z;
            [self.ox, self.oy] = whole;
            f.sub = sub;
            f.upc = f.upc.map(|u| u / m);
            f.mag *= m;
            self.fit = Some(f);
            self.thumb = [None; 2];
            return true;
        }
        let z = self.z * if zoom_in { 1.5 } else { 0.6666666666666666 };
        let Some(ppu) = ppu_at(self.z) else { return false };
        let px = ppu * z / self.z * char_max;
        if px.is_nan() || px >= ZOOM_IN_LIMIT_PX * k {
            return false;
        }
        self.z = z;
        self.thumb = [None; 2];
        if z <= 1.0 {
            self.ox = 0;
            self.oy = 0;
        }
        true
    }

    /// Zoom so that a rectangle of the plot becomes the view (#424: the right-button drag; the maintainer's decision
    /// after the smoke test, «exactly to the rectangle»). `centre` is the rectangle's centre measured from the plot's
    /// centre and `size` its size, in points; `cell` is the grid cell in points and `upc` the units per cell each scale
    /// shows now (Ω, power). `after(bars)` gives the grid's size and the pan spans the plane will have with or without
    /// the scroll bars (a zoomed view shows them, and they take room from the grid).
    ///
    /// One factor for both axes, the smaller of grid / rectangle, so that the whole rectangle fits and its larger side
    /// (against the grid) spans it; every scale is divided by exactly that factor, whatever value per cell it gives; the
    /// rectangle's centre becomes the plot's centre exactly (whole-cell pans and the rest below a cell). The wheel's
    /// 400 px gate does not apply (the plot is clipped to the grid); the zoom stops at [`ZOOM_MAX`]; `z` grows by the
    /// factor, or further when the pan limits it sets must reach the new pans. Refused, and the view left as it was,
    /// when the rectangle is empty, the plane has no finite scale to zoom (as the wheel: the Ω one, or the power one on
    /// a plane without an Ω scale, [`zoom_scale`]), or the zoom cannot grow.
    pub fn zoom_to_rect(&mut self, centre: [f32; 2], size: [f32; 2], cell: f32, upc: [f64; 2], after: impl Fn(bool) -> ([f32; 2], (i32, i32))) -> bool {
        let zs = upc[zoom_scale(upc)];
        if !(size[0] > 0.0 && size[1] > 0.0 && cell > 0.0 && zs > 0.0 && zs.is_finite()) {
            return false;
        }
        let o = self.origin_cells();
        let z0 = self.z;
        let fit = |bars: bool| {
            let (frame, spans) = after(bars);
            // The point under the rectangle's centre goes to the plot's centre: the origin moves away from it by the
            // factor. The factor stops where [`max_pan`]'s limit, round(n · z / 2), would need z past the ceiling to
            // reach the new pan (the cap is that limit's inverse: `reach` is linear in the pan), so the centre is
            // always exact and only the zoom is smaller.
            let d = [0, 1].map(|k| o[k] - f64::from(centre[k]) / f64::from(cell));
            let mut factor = f64::from((frame[0] / size[0]).min(frame[1] / size[1])).min(ZOOM_MAX / z0);
            for (span, dk) in [(spans.0, d[0]), (spans.1, d[1])] {
                let n = span / cell_px();
                if n > 0 && dk.abs() > 0.0 {
                    factor = factor.min((ZOOM_MAX * f64::from(n) / 2.0 - 1.0) / dk.abs());
                }
            }
            let at = d.map(|v| v * factor);
            let z = (z0 * factor).max(reach(spans.0, at[0])).max(reach(spans.1, at[1])).min(ZOOM_MAX);
            (factor, at, z)
        };
        // Whether the bars show after the zoom decides the grid it fits; they show when z > 1. Right at that edge (the
        // grid without bars asks for z > 1, the one with them for z ≤ 1) the grid with bars is fitted and z set just
        // past 1, so that the bars do show and the rectangle spans the grid it fitted.
        let (factor, at, mut z) = if z0 > 1.0 {
            fit(true)
        } else {
            let bare = fit(false);
            if bare.2 <= 1.0 { bare } else { fit(true) }
        };
        if z0 <= 1.0 && z <= 1.0 && fit(false).2 > 1.0 {
            z = 1.001;
        }
        if factor.is_nan() || factor <= 1.0 + 1e-9 {
            return false;
        }
        let (whole, sub) = split(at);
        let mag = self.fit.map_or(z0, |f| f.mag) * factor;
        self.z = z;
        [self.ox, self.oy] = whole;
        self.fit = Some(Fit { upc: upc.map(|u| if u > 0.0 && u.is_finite() { u / factor } else { 0.0 }), sub, mag });
        self.thumb = [None; 2];
        true
    }

    /// Pan one axis by up to `delta` cells (the middle-button drag, #424), stopping at `limit` where
    /// [`PlaneView::pan`] refuses the whole step.
    pub fn pan_clamped(&mut self, x_axis: bool, delta: i32, limit: i32) -> bool {
        let o = if x_axis { &mut self.ox } else { &mut self.oy };
        let n = o.saturating_add(delta).clamp(-limit.abs(), limit.abs());
        if n == *o {
            return false;
        }
        *o = n;
        self.thumb = [None; 2];
        true
    }

    /// The differential window's initial view: the origin pushed to the
    /// lower left in 2-cell steps, showing quadrant I.
    pub fn push_lower_left(&mut self, limit_x: i32, limit_y: i32) {
        while self.pan(false, 2, limit_y) {}
        while self.pan(true, -2, limit_x) {}
        self.initial_pending = false;
    }
}

/// Scroll bars of a zoomed plane: hidden at `z ≤ 1`, else range
/// 0..10000 with page `round(10000 / z)`. Returns `M = 10000 − page`.
pub fn scroll_range(z: f64) -> Option<(i32, i32)> {
    (z > 1.0).then(|| {
        let page = (10000.0 / z).round() as i32;
        (page, 10000 - page)
    })
}

/// Thumb position for a pan: `M/2 − o·M/(2·maxPan)`, rounded — the inverse of [`pan_from_scroll`], so the bar spans
/// the whole pan range (diff-pan, 0.9.0: without the 2 the thumb would sit at an end for
/// every pan past half the limit).
pub fn scroll_pos(o: i32, limit: i32, m: i32) -> i32 {
    if limit == 0 {
        m / 2
    } else {
        m / 2 - (f64::from(o) * f64::from(m) / (2.0 * f64::from(limit))).round() as i32
    }
}

/// Pan for a thumb position: `maxPan·(M/2 − pos)·2/M`,
/// rounded to the nearest cell and kept within ±limit (a drag to
/// the end reads M + 1); [`scroll_pos`] is its inverse.
pub fn pan_from_scroll(pos: i32, limit: i32, m: i32) -> i32 {
    if m == 0 {
        0
    } else {
        let l = limit.abs();
        ((f64::from(limit) * f64::from(m / 2 - pos) * 2.0 / f64::from(m)).round() as i32).clamp(-l, l)
    }
}

/// Line / page step of the thumb (±100).
pub fn scroll_step(pos: i32, forward: bool, m: i32) -> i32 {
    if forward {
        if pos + 100 < m {
            pos + 100
        } else {
            m - 1
        }
    } else if pos - 100 <= 0 {
        0
    } else {
        pos - 100
    }
}

// ---- even-odd scanline fill ----------------------------------------------

/// Horizontal spans `(y, x0, x1)` covering the even-odd interior of `rings`
/// (screen coordinates) on the pixel rows `y0..y1`, sampled at row centres —
/// the fill of a GDI region clipped to itself.
pub fn scanline_spans(rings: &[Vec<[f32; 2]>], y0: i32, y1: i32) -> Vec<(i32, f32, f32)> {
    let mut out = Vec::new();
    let mut xs: Vec<f32> = Vec::new();
    for y in y0..y1 {
        let yc = y as f32 + 0.5;
        xs.clear();
        for ring in rings {
            let n = ring.len();
            if n < 3 {
                continue;
            }
            for k in 0..n {
                let [ax, ay] = ring[k];
                let [bx, by] = ring[(k + 1) % n];
                if (ay <= yc) != (by <= yc) {
                    xs.push(ax + (yc - ay) / (by - ay) * (bx - ax));
                }
            }
        }
        xs.sort_by(|a, b| a.total_cmp(b));
        for p in xs.as_chunks::<2>().0 {
            if p[1] > p[0] {
                out.push((y, p[0], p[1]));
            }
        }
    }
    out
}

/// The pixels of a region from `spans` (scanline_spans' rows) as (row,
/// first, end) runs: a pixel in when its centre is.
pub fn region_runs(spans: &[(i32, f32, f32)]) -> Vec<(i32, i32, i32)> {
    spans
        .iter()
        .filter_map(|&(y, x0, x1)| {
            let (a, b) = ((x0 - 0.5).ceil() as i32, (x1 - 0.5).ceil() as i32);
            (b > a).then_some((y, a, b))
        })
        .collect()
}

/// `FrameRgn(…, 1, 1)` over the region of `spans` (scanline_spans'
/// rows): the region's pixels (`region_runs`) with any
/// of its 8 neighbours outside it (a slope's frame doubles at each
/// step, a straight edge stays 1 px), as (row, first, end) runs.
pub fn frame_runs(spans: &[(i32, f32, f32)]) -> Vec<(i32, i32, i32)> {
    use std::collections::BTreeMap;
    let mut rows: BTreeMap<i32, Vec<(i32, i32)>> = BTreeMap::new();
    for (y, a, b) in region_runs(spans) {
        rows.entry(y).or_default().push((a, b));
    }
    let covers = |r: Option<&Vec<(i32, i32)>>, x: i32| r.is_some_and(|v| v.iter().any(|&(a, b)| a <= x && x < b));
    let mut out = Vec::new();
    for (&y, runs) in &rows {
        let (up, down) = (rows.get(&(y - 1)), rows.get(&(y + 1)));
        for &(a, b) in runs {
            let mut start: Option<i32> = None;
            for x in a..b {
                let edge = x == a || x == b - 1 || (x - 1..=x + 1).any(|k| !covers(up, k) || !covers(down, k));
                match (edge, start) {
                    (true, None) => start = Some(x),
                    (false, Some(s)) => {
                        out.push((y, s, x));
                        start = None;
                    }
                    _ => {}
                }
            }
            if let Some(s) = start {
                out.push((y, s, b));
            }
        }
    }
    out
}

// ---- vector and frequency layout ------------------------------------------

/// Does the plane's zoom snap back to 1? The larger
/// characteristic extent × the pixels per unit of the zoom's scale ([`zoom_scale`]) over 800 — a scale
/// with no extent is +∞ (a positive extent resets, none gives NaN: no).
///
/// The 800 px limit is scaled by `k` (the display scale on screen, 1 on paper).
pub fn zoom_resets(char_max: f64, ppu: Option<f64>, k: f64) -> bool {
    match ppu {
        Some(p) => char_max * p > ZOOM_RESET_PX * k,
        None => char_max > 0.0,
    }
}

/// The vector window's layout, in device units:
/// the bottom band's top `b` (the values table: 2m + count·(m + cy) high,
/// else the one-row legend m + cy), and the circle — radius the smallest
/// of the circle sitting on `b − m` that clears the header box's lower
/// left corner (m beyond it), half the width less m and half the band's
/// top less 2m; centre x the middle, y `min(Y − R, (b − top)/2 + m + cy)`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VectorLayout {
    pub b: f32,
    pub table: bool,
    pub r: f32,
    pub cx: f32,
    pub cy: f32,
}

/// `rect` = (left, top, right, bottom); `m` = 6·s, `cy` the font's "Ay"
/// height, `h` = ⌊3·cy/2⌋, `off` the header box's x offset, `count` the
/// shown phasors; `(m, ten)`: the margin and the header's top offset (10, scaled on screen).
pub fn vector_layout((left, top, right, bottom): (f32, f32, f32, f32), (m, ten): (f32, f32), cy: f32, h: f32, off: f32, count: usize, values: bool) -> VectorLayout {
    let table = values && (count as f32 + 6.0) * h < bottom - top;
    let b = if table { bottom - 2.0 * m - count as f32 * (m + cy) } else { bottom - (m + cy) };
    let w = right - left;
    let y = b - top - m;
    let hb = m + 2.0 * h + ten;
    let dx = off - m - w / 2.0;
    let r1 = (dx * dx + (hb - y) * (hb - y)) / (2.0 * (y - hb));
    let r1 = if r1.is_nan() { f32::INFINITY } else { r1 };
    let r = r1.min(w / 2.0 - m).min((b - top - 2.0 * m) / 2.0).max(0.0).floor();
    VectorLayout { b, table, r, cx: (left + w / 2.0).floor(), cy: (top + (y - r).min((b - top) / 2.0 + m + cy)).floor() }
}

/// The values table's column widths (#445): `avail` the room between the table's margins, `name_full` / `val_full` the
/// natural widths of the name column and of one value column (two of them), `name_min` the name column's least width,
/// `val_need` the widest value text of a row plus its two paddings. A table that fits keeps its natural widths. A
/// wider one fills `avail`: the value columns give up only what is needed, down to `val_need`, and only then the name
/// column is cut (to `name_min`); if even that does not fit the values give way too and their texts are cut. The
/// widths follow `avail` continuously. Returns `(name, value)`.
pub fn narrow_table_cols(avail: f32, name_full: f32, val_full: f32, name_min: f32, val_need: f32) -> (f32, f32) {
    if name_full + 2.0 * val_full <= avail {
        return (name_full, val_full);
    }
    // They give up only what is needed to fit: the table fills `avail` and grows continuously from the natural one.
    let val = val_full.min(val_need.max((avail - name_full) / 2.0));
    let name = (avail - 2.0 * val).clamp(name_min.min(name_full), name_full);
    // Not even the name's least width fits beside the values: the values give way.
    (name, val.min(((avail - name) / 2.0).max(0.0)))
}

/// The line GDI's `Rectangle` leaves of a frequency bar with no height
/// (#158, #238): nothing under the screen's 1-pixel pen, a
/// line `s` device pixels thick (the pen's width) under a wider print pen.
/// `Rectangle` strokes the path from the top to the bottom minus one, so a
/// box one row tall is the same flat line as one with no height: both
/// leave `s` rows centred on the top row (the rows from `top - s / 2`).
/// `Some(thickness)` in device pixels.
pub fn flat_bar_pen(s: i32, height: i32) -> Option<i32> {
    (height <= 1 && s > 1).then_some(s)
}

/// Whether a bar `height` device rows tall at print scale `s` is the flat line of [`flat_bar_pen`] (drawn, or not
/// at all under the 1-pixel pen) and not a box: no height always; one row only under a wider pen. At s = 1 a box one
/// row tall is still a box, GradientFill filling its row and the pen drawing it.
pub fn is_flat_bar(s: i32, height: i32) -> bool {
    height <= i32::from(s > 1)
}

/// The one-row legend's start x: centred by a
/// truncating halving while the window is strictly wider than the row,
/// else `m` from `origin` — the window's own origin on screen and in the
/// preview, but the DC's origin on a real print, where the painter gets
/// R in page coordinates and the start is the page's `m`, left of R
/// (#191). A row that does not fit overflows to the right only.
pub fn vector_legend_x(left: f32, origin: f32, width: f32, total: f32, m: f32) -> f32 {
    if width > total {
        left + ((width - total) / 2.0).trunc()
    } else {
        origin + m
    }
}

/// Number of concentric circles of the vector grid:
/// `n = ⌊R/50⌋` → 4 when n < 4, 5 when 4..9, 10 from 10.
pub fn vector_circles(radius: f32) -> usize {
    match (radius / 50.0).floor() as i64 {
        n if n < 4 => 4,
        n if n < 10 => 5,
        _ => 10,
    }
}

/// Frequency x label: `"%-.0f"` when integral, else `"%-.1f"`.
pub fn freq_x_label(hz: f64) -> String {
    if hz.fract() == 0.0 {
        format!("{hz:.0}")
    } else {
        format!("{hz:.1}")
    }
}

// ---- context menus --------------------------------------------------------

/// A command of a diagram window; each variant's doc gives its menu item or toolbar button.
#[derive(Debug, Clone, PartialEq)]
pub enum DiagCmd {
    /// «Створити»: the pair dialog (`PairDialog`).
    CreatePairs,
    /// «Показати всі» / «Приховати всі».
    ShowAll(bool),
    /// Toggle channel i's diagram flag (analog then computed).
    ToggleChan(usize),
    /// Toggle pair j (circle: after the channels; differential: the only items).
    TogglePair(usize),
    /// «Відображати характеристики повернення» (menu or toolbar).
    ShowReset,
    /// «Діапазон між візирами» (menu or toolbar).
    BetweenCursors,
    /// Readout mode 1 or 2 (menu or toolbar), the checked one
    /// returning to 0; the differential diagram's one item toggles.
    Readout(u8),
    /// «Перезавантажити бази характеристик» (menu or toolbar).
    Reload,
    /// Toolbar: zoom ×1.5 / ×⅔.
    Zoom(bool),
    /// Toolbar: (x axis, delta) — ↑ oy −2, ↓ oy +2, ← ox −2, → ox +2.
    Pan(bool, i32),
    /// Toolbar: pop the «Канали» submenu at the pointer.
    ChannelsMenu,
    /// Toolbar: pop the «Відлік кутів» submenu at the pointer.
    AngleMenu,
    /// «Абсолютний кут» (None) or a channel: the angle reference.
    AngleRef(Option<String>),
    /// «Показувати значення» (vector; menu or toolbar).
    ShowValues,
    /// «Лише напрямок» (menu or toolbar).
    DirectionOnly,
    /// «Налаштування» (frequency): the frequency settings dialog (`FreqDialog`).
    FreqSettings,
    /// The visors the diagram reads (#156, decision 16): the record's, a visor or a pair.
    Visor(crate::diaginst::VisorChoice),
}

/// A channel as a diagram menu lists it: index (analog, then computed),
/// name, unit, the diagram flag.
#[derive(Debug, Clone)]
pub struct MenuChan {
    pub idx: usize,
    pub name: String,
    pub unit: String,
    pub on: bool,
}

/// Insert `e` at `pos` like `InsertMenu(MF_BYPOSITION)`: past the end appends.
fn insert_at(list: &mut Vec<Entry<DiagCmd>>, pos: usize, e: Entry<DiagCmd>) {
    let p = pos.min(list.len());
    list.insert(p, e);
}

fn check(label: impl Into<String>, on: bool, cmd: DiagCmd) -> Entry<DiagCmd> {
    Entry::item(label, true, Mark::Check(on), cmd)
}

/// The circle menu's «Канали» submenu: «Створити», «Показати всі»,
/// «Приховати всі», ─, then each eligible (Ohm / VA) channel inserted at position
/// `i + 3` and each R | X pair at `nCh + 4 + j` — positions past the end
/// append, as `InsertMenu(MF_BYPOSITION)` does.
pub fn circle_channels_menu(doc_open: bool, chans: &[MenuChan], n_ch: usize, pairs: &[ChanPair]) -> Vec<Entry<DiagCmd>> {
    let mut m = vec![
        Entry::item(tr("diag-create"), doc_open, Mark::None, DiagCmd::CreatePairs),
        Entry::item(tr("diag-show-all"), true, Mark::Image(MenuImage::EyePlus), DiagCmd::ShowAll(true)),
        Entry::item(tr("diag-hide-all"), true, Mark::Image(MenuImage::EyeMinus), DiagCmd::ShowAll(false)),
        Entry::Sep,
    ];
    for c in chans.iter().filter(|c| circle_pane_unit_ok(&c.unit)) {
        insert_at(&mut m, c.idx + 3, check(c.name.clone(), c.on, DiagCmd::ToggleChan(c.idx)));
    }
    for (j, p) in pairs.iter().enumerate() {
        insert_at(&mut m, n_ch + 4 + j, check(p.menu_label(), p.on, DiagCmd::TogglePair(j)));
    }
    m
}

/// The differential menu's «Канали» submenu: the Iдиф | Iгальм pairs
/// inserted at position 4 + j, after the separator.
pub fn diff_channels_menu(doc_open: bool, pairs: &[ChanPair]) -> Vec<Entry<DiagCmd>> {
    let mut m = vec![
        Entry::item(tr("diag-create"), doc_open, Mark::None, DiagCmd::CreatePairs),
        Entry::item(tr("diag-show-all"), true, Mark::Image(MenuImage::EyePlus), DiagCmd::ShowAll(true)),
        Entry::item(tr("diag-hide-all"), true, Mark::Image(MenuImage::EyeMinus), DiagCmd::ShowAll(false)),
        Entry::Sep,
    ];
    for (j, p) in pairs.iter().enumerate() {
        insert_at(&mut m, j + 4, check(p.menu_label(), p.on, DiagCmd::TogglePair(j)));
    }
    m
}

/// The circle or differential diagram's menu, in order.
pub fn plane_menu(diff: bool, channels: Vec<Entry<DiagCmd>>, show_reset: bool, between: bool, readout: u8) -> Vec<Entry<DiagCmd>> {
    let mut m = vec![
        Entry::sub(tr("diag-channels"), channels),
        Entry::Sep,
        check(tr("diag-show-reset"), show_reset, DiagCmd::ShowReset),
        check(tr("diag-between"), between, DiagCmd::BetweenCursors),
    ];
    if diff {
        m.push(check(tr("diag-show-values"), readout != 0, DiagCmd::Readout(1)));
    } else {
        m.push(check(tr("diag-show-reim"), readout == 1, DiagCmd::Readout(1)));
        m.push(check(tr("diag-show-polar"), readout == 2, DiagCmd::Readout(2)));
    }
    m.push(Entry::Sep);
    m.push(Entry::item(tr("diag-reload"), true, Mark::None, DiagCmd::Reload));
    m
}

/// The vector / frequency menu's «Канали» submenu: «Показати всі», «Приховати всі», ─ and the
/// listed channels inserted at position `3 + i`, after the separator
/// (a skipped channel leaves no hole).
pub fn simple_channels_menu(chans: &[MenuChan]) -> Vec<Entry<DiagCmd>> {
    let mut m = vec![
        Entry::item(tr("diag-show-all"), true, Mark::Image(MenuImage::EyePlus), DiagCmd::ShowAll(true)),
        Entry::item(tr("diag-hide-all"), true, Mark::Image(MenuImage::EyeMinus), DiagCmd::ShowAll(false)),
        Entry::Sep,
    ];
    for c in chans {
        insert_at(&mut m, c.idx + 3, check(c.name.clone(), c.on, DiagCmd::ToggleChan(c.idx)));
    }
    m
}

/// «Відлік кутів» (vector menu): «Абсолютний кут», ─, then the
/// vector-flagged channels as a radio group.
pub fn angle_menu(flagged: &[String], current: Option<&str>) -> Vec<Entry<DiagCmd>> {
    let mut m = vec![
        Entry::item(tr("diag-abs-angle"), true, Mark::Radio(current.is_none()), DiagCmd::AngleRef(None)),
        Entry::Sep,
    ];
    for n in flagged {
        m.push(Entry::item(n.clone(), true, Mark::Radio(current == Some(n.as_str())), DiagCmd::AngleRef(Some(n.clone()))));
    }
    m
}

/// The vector diagram's menu, without the angles-in-radians item.
pub fn vector_menu(channels: Vec<Entry<DiagCmd>>, angles: Vec<Entry<DiagCmd>>, show_values: bool, dir_only: bool) -> Vec<Entry<DiagCmd>> {
    vec![
        Entry::sub(tr("diag-channels"), channels),
        Entry::Sep,
        Entry::sub(tr("diag-angle-ref"), angles),
        Entry::Sep,
        check(tr("diag-show-values"), show_values, DiagCmd::ShowValues),
        check(tr("diag-dir-only"), dir_only, DiagCmd::DirectionOnly),
    ]
}

/// The frequency diagram's menu.
pub fn freq_menu(channels: Vec<Entry<DiagCmd>>) -> Vec<Entry<DiagCmd>> {
    vec![Entry::sub(tr("diag-channels"), channels), Entry::Sep, Entry::item(tr("diag-settings"), true, Mark::None, DiagCmd::FreqSettings)]
}

/// The frequency diagram's geometry in device pixels for the
/// rect `(left, top, right, bottom)`, scale `s`, `n` channels, bins
/// `0..=k` and the passed font's height `h`; `None` with no channel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FreqGeom {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
    pub s: i32,
    /// On the screen the lengths in `px` follow the display scale (`s` is 1 then); on paper they are `s` times.
    pub screen: bool,
    pub h: i32,
    /// `R.bottom − 20·s`: the name band's top.
    pub b: i32,
    pub panel_w: i32,
    pub slot: i32,
    /// The bar width and its inset in the slot: the slot, or 10·s centred.
    pub bar: i32,
    pub inset: i32,
    /// The usable bar height `B − 30·s − h − R.top` (≤ 0: no bars).
    pub u: i32,
}

pub fn freq_geom(rect: (i32, i32, i32, i32), s: i32, n: usize, k: usize, h: i32) -> Option<FreqGeom> {
    freq_geom_on(rect, s, false, n, k, h)
}

/// [`freq_geom`] on the screen: the 100 % lengths follow the display scale (`dpi::s`).
pub fn freq_geom_screen(rect: (i32, i32, i32, i32), n: usize, k: usize, h: i32) -> Option<FreqGeom> {
    freq_geom_on(rect, 1, true, n, k, h)
}

fn freq_geom_on((left, top, right, bottom): (i32, i32, i32, i32), s: i32, screen: bool, n: usize, k: usize, h: i32) -> Option<FreqGeom> {
    if n == 0 {
        return None;
    }
    let px = |v: i32| if screen { crate::dpi::s(v as f32) as i32 } else { v * s };
    let b = bottom - px(20);
    let panel_w = (right - px(12) - left) / n as i32;
    let slot = panel_w / (k as i32 + 1);
    let (bar, inset) = if slot > px(10) { (px(10), (slot - px(10)) / 2) } else { (slot, 0) };
    Some(FreqGeom { left, top, right, bottom, s, screen, h, b, panel_w, slot, bar, inset, u: b - px(30) - h - top })
}

/// How the frequency panels are placed: one row on screen;
/// in print a search over rows and columns ([`FreqGeom::print_tiling`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FreqTiling {
    pub rows: i32,
    pub cols: i32,
    pub panel_w: i32,
    pub row_h: i32,
    /// The plot height factor (< 1 for width-limited cells).
    pub f: f64,
    /// The horizontal inset of the bars in their panel.
    pub e: i32,
    pub slot: i32,
    pub bar: i32,
    pub inset: i32,
    /// The x labels' slot (the uninset `panelW/(K+1)`).
    pub slot1: i32,
}

impl FreqGeom {
    /// A length kept in raw device pixels on paper (not times `s`): `v` on paper, the display scale on screen.
    pub fn dev(&self, v: i32) -> i32 {
        if self.screen {
            crate::dpi::s(v as f32) as i32
        } else {
            v
        }
    }

    /// A length given at 100 % (device pixels at s = 1): scaled by the print scale, or on the screen by the display's.
    pub fn px(&self, v: i32) -> i32 {
        if self.screen {
            crate::dpi::s(v as f32) as i32
        } else {
            v * self.s
        }
    }

    /// `H = B − R.top`.
    pub fn plot_h(&self) -> i32 {
        self.b - self.top
    }

    pub fn screen_tiling(&self, n: usize) -> FreqTiling {
        FreqTiling { rows: 1, cols: n as i32, panel_w: self.panel_w, row_h: self.plot_h(), f: 1.0, e: 0, slot: self.slot, bar: self.bar, inset: self.inset, slot1: self.slot }
    }

    /// The print search: for 1..10 rows, `cols = ⌈n/rows⌉`, the cell area
    /// limited by width `⌊(⌊W/c⌋)²·a⌋` or height `⌊(⌊H/r⌋)²/a⌋` with `a`
    /// the screen panel's height / width; the largest minimum wins (ties
    /// keep fewer rows). Slot and bar widths are the screen ones (unscaled
    /// 12 and 10) rescaled to the page panel less the inset `e`.
    pub fn print_tiling(&self, n: usize, k: usize, (cw, ch): (i32, i32)) -> FreqTiling {
        let (w, h) = (self.right - self.left, self.plot_h());
        let a = f64::from(ch) / f64::from(cw / n as i32);
        let (mut rows, mut cols, mut fac, mut best) = (1, n as i32, 1.0, 0i64);
        for r in 1..=10i32 {
            let c = (n as i32 + r - 1) / r;
            let a1 = (f64::from(w / c).powi(2) * a).floor();
            let a2 = (f64::from(h / r).powi(2) / a).floor();
            let m = a1.min(a2);
            if m.is_finite() && m as i64 > best {
                best = m as i64;
                (rows, cols) = (r, c);
                fac = if m == a2 { 1.0 } else { (a1 / a2).sqrt() };
            }
        }
        let panel_w = (self.right - self.px(12) - self.left) / cols;
        let row_h = h / rows;
        let fit = f64::from(h) * f64::from(cw) / (f64::from(ch) * n as f64 * f64::from(rows));
        let e = if fit.is_finite() { ((f64::from(panel_w) - fit).floor() as i32 / 2).max(0) } else { 0 };
        let s_panel = (cw - 12) / n as i32;
        let s_slot = s_panel / (k as i32 + 1);
        let pp = f64::from(panel_w - 2 * e);
        let (slot, bar) = if s_panel > 0 {
            ((f64::from(s_slot) * pp / f64::from(s_panel)).floor() as i32, (f64::from(s_slot.min(10)) * pp / f64::from(s_panel)).floor() as i32)
        } else {
            // A hidden pane: guarded against a division by zero.
            let sl = (panel_w - 2 * e) / (k as i32 + 1);
            (sl, sl.min(self.px(10)))
        };
        FreqTiling { rows, cols, panel_w, row_h, f: fac, e, slot, bar, inset: (slot - bar) / 2, slot1: panel_w / (k as i32 + 1) }
    }
}

impl FreqTiling {
    /// Panel `i`'s (column, row); row 0 at the top.
    pub fn cell(&self, i: usize) -> (i32, i32) {
        (i as i32 % self.cols, i as i32 / self.cols)
    }

    /// Bar slot `k` of column `c`, from R.left.
    pub fn slot_left(&self, g: &FreqGeom, c: i32, k: usize) -> i32 {
        c * self.panel_w + g.px(12) + self.e + k as i32 * (self.slot - 1)
    }

    /// X label `k` of column `c`, from R.left (no inset, the uninset slot).
    pub fn label_left(&self, g: &FreqGeom, c: i32, k: usize) -> i32 {
        c * self.panel_w + g.px(12) + k as i32 * (self.slot1 - 1)
    }

    /// Row `r`'s bottom `R.top + (r+1)·rowH` (B on screen).
    pub fn row_bottom(&self, g: &FreqGeom, r: i32) -> i32 {
        g.top + (r + 1) * self.row_h
    }

    /// The usable bar height `H·f/rows − 30·s − h` (the skip test uses
    /// the whole `H − 30·s − h`).
    pub fn u(&self, g: &FreqGeom) -> f64 {
        f64::from(g.plot_h()) * self.f / f64::from(self.rows) - f64::from(g.px(30) + g.h)
    }

    /// A bar's top offset in its cell: `round((1 − v/max)·U)` (half up)
    /// plus `⌊(1 − f)·H/rows⌋`.
    pub fn bar_offset(&self, g: &FreqGeom, v: f64, max: f64) -> i32 {
        let y = (1.0 - v / max) * self.u(g);
        let fl = y.floor();
        let t = if y - fl >= 0.5 { fl + 1.0 } else { fl };
        t as i32 + ((1.0 - self.f) * f64::from(g.plot_h()) / f64::from(self.rows)).floor() as i32
    }

    /// The swatch's left edge of column `c` for a name `w_name` wide.
    pub fn swatch_x(&self, g: &FreqGeom, c: i32, w_name: i32) -> i32 {
        g.left + c * self.panel_w + g.px(6) + (self.panel_w - w_name - g.px(10)) / 2
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// #238: under the wider print pen a bar one row tall is the flat line; at s = 1 (the screen, a printer under
    /// 192 dpi) it stays a box and draws its row; with no height it is flat at every scale.
    #[test]
    fn a_bar_one_row_tall_is_flat_only_under_a_wider_pen() {
        assert!(is_flat_bar(6, 0) && is_flat_bar(6, 1) && is_flat_bar(6, -2));
        assert!(!is_flat_bar(6, 2));
        assert!(is_flat_bar(1, 0) && is_flat_bar(1, -1));
        assert!(!is_flat_bar(1, 1), "one row at s = 1 is a box");
        assert_eq!(flat_bar_pen(1, 0), None, "and a bar with no height draws nothing there");
    }

    fn labels(m: &[Entry<DiagCmd>]) -> Vec<String> {
        m.iter()
            .map(|e| match e {
                Entry::Item { label, .. } => label.clone(),
                Entry::Sub { label, .. } => format!("{label} ▸"),
                Entry::Sep => "─".into(),
            })
            .collect()
    }

    #[test]
    fn vector_layout_clears_the_header() {
        // 400 × 300, legend band: b = 300 − (6 + 14); the header corner
        // (250 − 6, 58) bounds R to 112; centre y min(274 − 112, 140 + 20).
        let l = vector_layout((0.0, 0.0, 400.0, 300.0), (6.0, 10.0), 14.0, 21.0, 250.0, 3, false);
        assert_eq!((l.b, l.table, l.r, l.cx, l.cy), (280.0, false, 112.0, 200.0, 160.0));
        // The values table: 2m + 3·(m + cy) high while (3 + 6)·h fits.
        let t = vector_layout((0.0, 0.0, 400.0, 300.0), (6.0, 10.0), 14.0, 21.0, 250.0, 3, true);
        assert_eq!((t.b, t.table), (228.0, true));
        assert!(!vector_layout((0.0, 0.0, 400.0, 150.0), (6.0, 10.0), 14.0, 21.0, 250.0, 3, true).table, "no room: the legend");
    }

    #[test]
    fn vector_legend_starts_m_from_the_window_when_it_does_not_fit() {
        assert_eq!(vector_legend_x(740.0, 740.0, 400.0, 301.0, 6.0), 789.0);
        // Equal widths do not centre; a wider row starts at left + m.
        assert_eq!(vector_legend_x(740.0, 740.0, 400.0, 400.0, 6.0), 746.0);
        assert_eq!(vector_legend_x(740.0, 740.0, 400.0, 900.0, 6.0), 746.0);
        // A real print: R sits 72 points into the page and the start is the page's m.
        assert_eq!(vector_legend_x(72.0, 0.0, 400.0, 900.0, 6.0), 6.0);
        assert_eq!(vector_legend_x(72.0, 0.0, 400.0, 301.0, 6.0), 121.0, "centred in R as before");
    }

    #[test]
    fn nice_rounds_one_digit_up() {
        assert_eq!(nice_up(0.0), 0.0);
        assert_eq!(nice_up(3.2), 4.0);
        assert_eq!(nice_up(41.0), 50.0);
        assert_eq!(nice_up(0.0123), 0.02);
        assert_eq!(nice_up(-7.5), -8.0);
        assert_eq!(nice_up(100.0), 100.0);
    }

    #[test]
    fn scale_cells_from_the_nearer_edge() {
        // 400×300 plot: min(200, 150) / 19 = 7 cells; max 30 Ω → 30/7 → 5.
        let s = plane_scale(400, 300, 1.0, [30.0, 0.0]);
        assert_eq!((s.cell, s.cells), (19, 7));
        assert_eq!(s.upc, [5.0, 0.0]);
        assert_eq!(s.ppu, [Some(19.0 / 5.0), None]);
        // Zoomed ×1.5: 30/10.5 = 2.86 → 3.
        assert_eq!(plane_scale(400, 300, 1.5, [30.0, 0.0]).upc[0], 3.0);
        // On paper the cell is ⌊96·s/5⌋ device px: 96 at s = 5,
        // not 5 × 19; the cells counted in device px.
        let p = plane_scale_s(400, 300, 1.0, [30.0, 0.0], 5.0);
        assert_eq!((p.cell, p.cells, p.half_cells), (96, 7, (10, 7)));
        assert_eq!(p.cell_pt, 19.2);
    }

    /// #35: the plane's cell is the system DPI's ⌊LOGPIXELSX·s/5⌋, not
    /// the 96 dpi's: 24 px at 125 %, 28 at 150 % on the screen, the print's cell on the same dpi,
    /// the pan limit counting the same cells.
    #[test]
    fn the_planes_cell_follows_the_system_dpi() {
        for (dpi, cell, cells, limit) in [(96u32, 19, 7, 11), (120, 24, 6, 8), (144, 28, 5, 7), (192, 38, 3, 5)] {
            crate::dpi::set(dpi);
            let s = plane_scale(400, 300, 1.0, [30.0, 0.0]);
            assert_eq!((s.cell, s.cells), (cell, cells), "dpi {dpi}");
            assert_eq!(s.ppu[0], Some(f64::from(cell) / s.upc[0]), "dpi {dpi}");
            assert_eq!(max_pan(400, 1.0), limit, "dpi {dpi}");
            // On paper: ⌊dpi·s/5⌋ device px.
            let p = plane_scale_s(400, 300, 1.0, [30.0, 0.0], 5.0);
            assert_eq!(p.cell, dpi as i32, "dpi {dpi}");
        }
    }

    #[test]
    fn wheel_modifiers_and_pan_limits() {
        assert_eq!(wheel_action(true, true, false), WheelAct::Zoom(true));
        assert_eq!(wheel_action(false, false, true), WheelAct::PanX(-2));
        assert_eq!(wheel_action(true, true, true), WheelAct::PanY(2), "Ctrl+Shift is not exactly Ctrl");
        assert_eq!(max_pan(400, 1.0), 11); // (400/19 = 21) · 0.5 → 10.5 → 11
        let mut v = PlaneView::default();
        assert!(v.pan(false, 2, 3));
        assert!(!v.pan(false, 2, 3), "|4| > 3 refused");
        assert_eq!(v.oy, 2);
    }

    #[test]
    fn zoom_limits_and_pan_reset() {
        let mut v = PlaneView { ox: 4, oy: -2, ..Default::default() };
        let ppu = |z: f64| Some(20.0 * z);
        // 10 Ω at 20 px/Ω × 1.5 = 300 px < 400: accepted.
        assert!(v.zoom(true, 10.0, ppu, 1.0, (600, 400)));
        assert_eq!(v.z, 1.5);
        // 30 px/Ω × 1.5 × 10 Ω = 450 px: refused.
        assert!(!v.zoom(true, 10.0, ppu, 1.0, (600, 400)));
        // The gate holds both ways: no finite scale refuses a zoom-out too.
        assert!(!v.zoom(false, 0.0, |_| None, 1.0, (600, 400)), "no finite scale: refused");
        assert!(!v.zoom(false, 30.0, ppu, 1.0, (600, 400)), "30 px/Ω × ⅔ × 30 Ω = 600 px: refused");
        assert!(v.zoom(false, 10.0, ppu, 1.0, (600, 400)));
        assert_eq!(v.z, 1.0, "1.5 × 0.666… rounds to 1");
        assert_eq!((v.ox, v.oy), (0, 0), "z ≤ 1 resets the pans");
    }

    #[test]
    fn differential_initial_view_goes_lower_left() {
        let mut v = PlaneView { initial_pending: true, ..Default::default() };
        v.push_lower_left(7, 5);
        assert_eq!((v.ox, v.oy, v.initial_pending), (-6, 4, false));
    }

    #[test]
    fn a_regions_frame_is_its_edge_pixels() {
        // A 4 × 3 block: its ring of 10 pixels; a step: the lower row's
        // pixels up to the upper one's first.
        let block = [(0, 0.0, 4.0), (1, 0.0, 4.0), (2, 0.0, 4.0)];
        assert_eq!(frame_runs(&block), vec![(0, 0, 4), (1, 0, 1), (1, 3, 4), (2, 0, 4)]);
        let stair = [(0, 2.0, 6.0), (1, 0.0, 6.0), (2, 0.0, 6.0)];
        assert_eq!(frame_runs(&stair), vec![(0, 2, 6), (1, 0, 3), (1, 5, 6), (2, 0, 6)]);
    }

    #[test]
    fn scrollbar_mapping_keeps_the_factor_2() {
        assert_eq!(scroll_range(1.0), None);
        let (page, m) = scroll_range(2.0).unwrap();
        assert_eq!((page, m), (5000, 5000));
        assert_eq!(scroll_pos(0, 10, m), 2500);
        assert_eq!(pan_from_scroll(1500, 10, m), 4, "pos → o keeps the factor 2");
        assert_eq!(scroll_step(50, false, m), 0);
        assert_eq!(scroll_step(4950, true, m), 4999);
    }

    /// diff-pan (0.9.0 smoke test): the thumb shows every pan within the limit — the whole bar spans −limit…limit
    /// (a thumb that sat at an end for any pan past half the limit would leave a differential plane pushed to its
    /// lower left with a thumb that never moved), and a thumb dragged to a place gives that pan back.
    #[test]
    fn the_thumb_spans_the_whole_pan_range() {
        let (_, m) = scroll_range(1.6).unwrap();
        for limit in [3, 10, 17] {
            let mut last = None;
            for o in -limit..=limit {
                let p = scroll_pos(o, limit, m);
                assert!((0..=m).contains(&p), "pan {o} of ±{limit}: thumb {p} outside 0…{m}");
                assert!(last.is_none_or(|l| p < l), "the thumb moves with every cell: pan {o}, {p} after {last:?}");
                assert_eq!(pan_from_scroll(p, limit, m), o, "the thumb's place gives the pan back");
                last = Some(p);
            }
        }
        // A drag to the end reads M + 1 (the bar's own range): the pan stays within the limit (diff-pan review, Minor 2),
        // also where the bar has fewer places than pans.
        for (z, limit) in [(1.001, 10), (1.6, 17), (1000.0, 26_000)] {
            let (_, m) = scroll_range(z).unwrap();
            assert_eq!(pan_from_scroll(m + 1, limit, m), -limit, "z {z}: M + 1");
            assert_eq!(pan_from_scroll(0, limit, m), limit, "z {z}: 0");
            let mut v = PlaneView { z, ..PlaneView::default() };
            v.scroll_to(true, m + 1, limit, m);
            assert_eq!(v.ox, -limit, "z {z}: scroll_to");
        }
    }

    /// The farthest edge a view reaches on axis `k` at its limit, in the world units of scale `s`, with the origin's
    /// place below a cell against it (−½).
    fn reached(limit: i32, sc: &PlaneScale, k: usize, s: usize) -> f64 {
        let half = if k == 0 { sc.half_cells.0 } else { sc.half_cells.1 };
        (f64::from(limit) - 0.5 + f64::from(half)) * sc.upc[s]
    }

    /// diff-pan (0.9.0 smoke test): a zoomed view pans at least over the whole area the unzoomed view could show —
    /// with the differential plane's initial push to the lower left that view sits at the pan limit, and a ×1.6 view
    /// stopped short of its far edge (Ires 16 of 18). Swept over the extents of both scales (the circle's power / V / A
    /// scale takes its round steps apart from the Ω one; none too), the views (round ones after wheel steps, whose nice
    /// scale can shrink a cell more than the zoom grows, and a rectangle's exact ones) and the plot sizes, both axes,
    /// the scroll bars (16 px) taken from the zoomed view; at most about a cell further on the scale that stepped most
    /// where the area sets the limit.
    #[test]
    fn a_zoomed_view_reaches_the_unzoomed_area() {
        crate::dpi::set(96);
        let mut checked = [0; 2];
        for (w, h) in [(300, 300), (340, 520), (420, 380), (560, 300), (700, 460), (500, 700)] {
            let spans = (w - 16, h - 36);
            for i in 0..300 {
                let omega = 0.05 * 10f64.powf(f64::from(i) / 60.0);
                for power in [0.0, 0.37, 13.0, 4100.0] {
                    let max = [omega, power];
                    let u1 = Unzoomed::of(w, h - 20, (w, h - 20), max, 1.0);
                    let round = [1.5, 2.25, 3.375, 5.0625].map(|z| (z, plane_scale(spans.0, spans.1, z, max)));
                    let fitted = [1.001, 1.6, 7.3, 40.0].map(|f| {
                        let mut sc = plane_scale(spans.0, spans.1, f, max);
                        sc.upc = u1.upc.map(|u| u / f);
                        (f, sc)
                    });
                    for (z, sc) in round.into_iter().chain(fitted) {
                        let lim = pan_limits(z, spans, &sc, Some(u1));
                        let mags: Vec<(usize, f64)> = (0..2).filter(|&s| u1.upc[s] > 0.0 && sc.upc[s] > 0.0).map(|s| (s, u1.upc[s] / sc.upc[s])).collect();
                        let top = mags.iter().map(|m| m.1).fold(0.0, f64::max);
                        for (k, l) in [lim.0, lim.1].into_iter().enumerate() {
                            let base = if k == 0 { max_pan(spans.0, z) } else { max_pan(spans.1, z) };
                            for &(s, m) in &mags {
                                let want = u1.far[k] * u1.upc[s];
                                let got = reached(l, &sc, k, s);
                                assert!(got >= want * (1.0 - 1e-12), "{w}×{h} max {max:?} z {z} axis {k} scale {s}: reaches {got} of {want}");
                                if l > base && m == top {
                                    assert!(got <= want + sc.upc[s] + 1e-9, "{w}×{h} max {max:?} z {z} axis {k} scale {s}: {got} goes past {want} by over a cell");
                                }
                                checked[s] += 1;
                            }
                        }
                    }
                }
            }
        }
        assert!(checked[0] > 50_000 && checked[1] > 30_000, "{checked:?}");
        // Up to z = 1 (and without a scale) the plain limit.
        let sc = plane_scale(600, 400, 1.0, [10.0, 0.0]);
        let u = Unzoomed::of(600, 400, (600, 400), [10.0, 0.0], 1.0);
        assert_eq!(pan_limits(1.0, (600, 400), &sc, Some(u)), (max_pan(600, 1.0), max_pan(400, 1.0)));
        assert_eq!(pan_limits(0.5, (600, 400), &sc, Some(u)), (max_pan(600, 0.5), max_pan(400, 0.5)));
        assert_eq!(pan_limits(3.0, (600, 400), &plane_scale(600, 400, 3.0, [0.0; 2]), Some(u)), (max_pan(600, 3.0), max_pan(400, 3.0)));
        assert_eq!(max_pan(400, 1.0), 11, "the plain limit unchanged");
    }

    /// diff-pan review (Important 1): one Ctrl + wheel step of a round view shrinks the cell by its nice scale, here
    /// from 2 to 0.7 for z = 1.5 (×2.86): the limit follows the real magnification, not z, and reaches the unzoomed
    /// edge; z alone (the plain limit and a limit from z) falls short.
    #[test]
    fn a_round_step_that_shrinks_the_cell_more_than_z_still_reaches() {
        crate::dpi::set(96);
        let (w, h) = (300, 300);
        let u = Unzoomed::of(w, h, (w, h), [7.2, 0.0], 1.0);
        assert_eq!(u.upc[0], 2.0);
        let spans = (w - 16, h - 16);
        let sc = plane_scale(spans.0, spans.1, 1.5, [7.2, 0.0]);
        assert!((sc.upc[0] - 0.7).abs() < 1e-12, "{}", sc.upc[0]);
        assert!(u.upc[0] / sc.upc[0] > 2.8, "the cell shrank by more than z");
        let lim = pan_limits(1.5, spans, &sc, Some(u));
        for (k, l) in [lim.0, lim.1].into_iter().enumerate() {
            assert!(reached(l, &sc, k, 0) >= u.far[k] * u.upc[0], "axis {k}: {} of {}", reached(l, &sc, k, 0), u.far[k] * u.upc[0]);
            let by_z = (1.5 * u.far[k] - f64::from(if k == 0 { sc.half_cells.0 } else { sc.half_cells.1 }) + 0.5).ceil() as i32;
            assert!(reached(by_z.max(max_pan(spans.0, 1.5)), &sc, k, 0) < u.far[k] * u.upc[0], "axis {k}: z alone falls short");
        }
    }

    /// diff-pan re-review (Important 1, round 2): the circle's two scales step apart. Plot 300 × 300 (7 cells), z = 3.375:
    /// Ω 0.009 → 0.003 per cell (×3) but power 0.03 → 0.009 (×3.33). The limit follows the larger, so power content the
    /// unzoomed view showed at its edge comes back into view; from the Ω scale alone it falls short.
    #[test]
    fn the_scale_that_steps_most_sets_the_limit() {
        crate::dpi::set(96);
        let (w, h) = (300, 300);
        let max = [0.06, 0.2];
        let u = Unzoomed::of(w, h, (w, h), max, 1.0);
        let spans = (w - 16, h - 16);
        let sc = plane_scale(spans.0, spans.1, 3.375, max);
        for (k, (a, b)) in [(0.009, 0.003), (0.03, 0.009)].into_iter().enumerate() {
            assert!((u.upc[k] - a).abs() < 1e-12 && (sc.upc[k] - b).abs() < 1e-12, "scale {k}: {} → {}", u.upc[k], sc.upc[k]);
        }
        assert!(u.upc[1] / sc.upc[1] > u.upc[0] / sc.upc[0] + 0.3, "power steps more than Ω");
        let lim = pan_limits(3.375, spans, &sc, Some(u));
        let omega_only = pan_limits(3.375, spans, &PlaneScale { upc: [sc.upc[0], 0.0], ..sc }, Some(u));
        for (k, (l, lo)) in [(lim.0, omega_only.0), (lim.1, omega_only.1)].into_iter().enumerate() {
            for s in 0..2 {
                assert!(reached(l, &sc, k, s) >= u.far[k] * u.upc[s], "axis {k} scale {s}: {} of {}", reached(l, &sc, k, s), u.far[k] * u.upc[s]);
            }
            assert!(reached(lo, &sc, k, 1) < u.far[k] * u.upc[1], "axis {k}: the Ω scale alone leaves power short");
        }
    }

    #[test]
    fn scanline_fill_punches_holes() {
        let outer = vec![[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]];
        let hole = vec![[3.0, 3.0], [7.0, 3.0], [7.0, 7.0], [3.0, 7.0]];
        let spans = scanline_spans(&[outer.clone(), hole], 0, 10);
        assert_eq!(spans.iter().filter(|s| s.0 == 1).count(), 1);
        let row5: Vec<_> = spans.iter().filter(|s| s.0 == 5).map(|s| (s.1, s.2)).collect();
        assert_eq!(row5, vec![(0.0, 3.0), (7.0, 10.0)]);
        assert!(scanline_spans(&[outer], 10, 12).is_empty());
    }

    #[test]
    fn vector_circle_rule() {
        assert_eq!(vector_circles(120.0), 4);
        assert_eq!(vector_circles(200.0), 5);
        assert_eq!(vector_circles(499.0), 5);
        assert_eq!(vector_circles(500.0), 10);
        assert_eq!(freq_x_label(50.0), "50");
        assert_eq!(freq_x_label(16.666), "16.7");
    }

    #[test]
    fn units_select_the_diagrams() {
        assert!(vector_unit_ok("A") && vector_unit_ok("") && vector_unit_ok("ном") && vector_unit_ok("nom") && !vector_unit_ok("Ohm"));
        assert!(circle_flag_unit_ok("var") && circle_flag_unit_ok("W") && !circle_flag_unit_ok("A"));
        assert!(circle_pane_unit_ok("VA") && !circle_pane_unit_ok("W"));
    }

    #[test]
    fn circle_channel_items_follow_insert_menu_positions() {
        let ch = |idx: usize, name: &str, unit: &str| MenuChan { idx, name: name.into(), unit: unit.into(), on: false };
        // Channels 0 and 1 eligible: inserted at 3 and 4, before the separator.
        let m = circle_channels_menu(true, &[ch(0, "Z1", "Ohm"), ch(1, "S", "VA")], 2, &[ChanPair::new("R", "X")]);
        assert_eq!(labels(&m), ["Створити", "Показати всі", "Приховати всі", "Z1", "S", "─", "R | X"]);
        // Only channel 5 eligible: position 8 is past the end → appended.
        let m = circle_channels_menu(true, &[ch(0, "Ia", "A"), ch(5, "Z", "Ohm")], 6, &[]);
        assert_eq!(labels(&m), ["Створити", "Показати всі", "Приховати всі", "─", "Z"]);
    }

    #[test]
    fn menus_in_resource_order() {
        let m = plane_menu(false, vec![], true, false, 2);
        assert_eq!(
            labels(&m),
            [
                "Канали ▸",
                "─",
                "Відображати характеристики повернення",
                "Діапазон між візирами",
                "Показувати дійсну та уявну частини",
                "Показувати діюче значення та кут",
                "─",
                "Перезавантажити бази характеристик"
            ]
        );
        let m = plane_menu(true, vec![], true, false, 1);
        assert_eq!(labels(&m)[4], "Показувати значення");
        let v = vector_menu(vec![], angle_menu(&["Ua".into()], Some("Ua")), true, false);
        assert_eq!(labels(&v), ["Канали ▸", "─", "Відлік кутів ▸", "─", "Показувати значення", "Лише напрямок"]);
        assert!(!labels(&v).iter().any(|l| l.contains("радиан")), "no radians item");
    }

    /// The frequency geometry on screen: a 600×200 client, 3 channels, 10 harmonics.
    #[test]
    fn frequency_geometry() {
        let g = freq_geom((0, 0, 600, 200), 1, 3, 10, 13).unwrap();
        assert_eq!((g.b, g.panel_w, g.slot, g.bar, g.inset, g.u), (180, 196, 17, 10, 3, 137));
        let t = g.screen_tiling(3);
        assert_eq!((t.slot_left(&g, 0, 0), t.slot_left(&g, 1, 2)), (12, 12 + 196 + 32));
        assert_eq!((t.bar_offset(&g, 1.0, 1.0), t.bar_offset(&g, 0.0, 1.0), t.bar_offset(&g, 0.5, 1.0)), (0, 137, 69));
        assert_eq!(t.swatch_x(&g, 0, 40), (196 - 40 - 10) / 2 + 6);
        // A narrow slot: the bar is the slot.
        let n = freq_geom((0, 0, 200, 200), 1, 3, 10, 13).unwrap();
        assert_eq!((n.slot, n.bar, n.inset), (5, 5, 0));
        assert!(freq_geom((0, 0, 200, 200), 1, 0, 10, 13).is_none());
    }

    /// A short, wide screen pane (6 channels) tiles a portrait
    /// page in 3 rows of 2; one row on screen equals the screen geometry.
    #[test]
    fn frequency_print_tiling() {
        let g = freq_geom((0, 0, 1100, 1520), 1, 6, 10, 13).unwrap();
        let t = g.print_tiling(6, 10, (1300, 200));
        assert_eq!((t.rows, t.cols), (3, 2));
        assert_eq!(t.cell(3), (1, 1));
        assert_eq!(t.row_h, 1500 / 3);
        assert_eq!(g.screen_tiling(6).row_bottom(&g, 0), g.b);
        // A hidden pane: no aspect, one row.
        assert_eq!(g.print_tiling(6, 10, (0, 0)).rows, 1);
    }

    /// A grid of 600 × 400 points with the pan spans of the same size, bars or not.
    fn grid600(_bars: bool) -> ([f32; 2], (i32, i32)) {
        ([600.0, 400.0], (600, 400))
    }

    /// The point under a drag's rectangle centre becomes the plot's centre exactly, and the smaller of the two ratios
    /// is the factor every scale is divided by, round or not (#424, «exactly to the rectangle»).
    #[test]
    fn zoom_to_rect_centres_the_rectangle_and_keeps_the_aspect() {
        let cell = cell_px() as f32;
        let mut v = PlaneView::default();
        // 120 × 70 rectangle 100 px right of and 40 px above the centre, in a 600 × 400 grid: the wide side gives
        // 600 / 120 = 5, the tall one 400 / 70 = 5.7; the 5 decides.
        assert!(v.zoom_to_rect([100.0, -40.0], [120.0, 70.0], cell, [3.0, 7.0], grid600));
        let f = v.fit.expect("a fitted view");
        assert_eq!(f.upc, [3.0 / 5.0, 7.0 / 5.0], "every scale divided by exactly the factor");
        let o = v.origin_cells();
        let want = [-100.0 / f64::from(cell) * 5.0, 40.0 / f64::from(cell) * 5.0];
        assert!((o[0] - want[0]).abs() < 1e-9 && (o[1] - want[1]).abs() < 1e-9, "{o:?} against {want:?}");
        assert!(f.sub.iter().all(|s| s.abs() <= 0.5), "whole cells in the pans, the rest below a cell: {f:?}");
        assert_eq!(v.z, 5.0);
        // The pans are within the limits of the new zoom.
        assert!(v.ox.abs() <= max_pan(600, v.z) && v.oy.abs() <= max_pan(400, v.z));
        // A second rectangle multiplies: the centre of the plot stays the reference.
        assert!(v.zoom_to_rect([0.0, 0.0], [300.0, 100.0], cell, f.upc, grid600));
        assert_eq!(v.fit.unwrap().upc, [3.0 / 5.0 / 2.0, 7.0 / 5.0 / 2.0]);
        let o2 = v.origin_cells();
        assert!((o2[0] - 2.0 * o[0]).abs() < 1e-9 && (o2[1] - 2.0 * o[1]).abs() < 1e-9, "{o2:?}");
    }

    #[test]
    fn zoom_to_rect_refuses_an_empty_rectangle_and_a_plane_without_a_scale() {
        let cell = cell_px() as f32;
        for (size, upc) in [([0.0, 20.0], [1.0, 1.0]), ([600.0, 400.0], [1.0, 1.0]), ([100.0, 100.0], [0.0, 0.0]), ([100.0, 100.0], [0.0, f64::INFINITY]), ([100.0, 100.0], [f64::INFINITY, 1.0])] {
            let mut v = PlaneView::default();
            assert!(!v.zoom_to_rect([0.0, 0.0], size, cell, upc, grid600) && v == PlaneView::default(), "{size:?} {upc:?}");
        }
    }

    /// #431: a plane with only the power scale zooms to a rectangle on it; the power scale is divided by the factor.
    #[test]
    fn zoom_to_rect_zooms_a_plane_with_only_the_power_scale() {
        let cell = cell_px() as f32;
        let mut v = PlaneView::default();
        assert!(v.zoom_to_rect([0.0, 0.0], [300.0, 100.0], cell, [0.0, 7.0], grid600));
        let f = v.fit.expect("a rectangle's view");
        assert!(v.z > 1.0 && f.upc[0] == 0.0 && f.upc[1] > 0.0 && f.upc[1] < 7.0, "{v:?}");
        assert_eq!((zoom_scale([5.0, 7.0]), zoom_scale([0.0, 7.0]), zoom_scale([0.0, 0.0])), (0, 1, 1));
    }

    /// A rectangle at the grid's edge, deep in a zoomed view: the new pans may lie past the old zoom's limits, so z grows
    /// until its limits reach them, and the centre is still exact.
    #[test]
    fn zoom_to_rect_raises_the_pan_limits_to_its_centre() {
        let cell = cell_px() as f32;
        let mut v = PlaneView { z: 1.0, ox: max_pan(600, 1.0), ..PlaneView::default() };
        assert!(v.zoom_to_rect([-290.0, 0.0], [20.0, 12.0], cell, [1.0, 0.0], grid600));
        let want = (f64::from(max_pan(600, 1.0)) + 290.0 / f64::from(cell)) * 30.0;
        assert!((v.origin_cells()[0] - want).abs() < 1e-9, "{v:?}");
        assert!(v.z >= 30.0 && v.ox.abs() <= max_pan(600, v.z), "z {} limit {} pan {}", v.z, max_pan(600, v.z), v.ox);
        assert_eq!(v.fit.unwrap().upc, [1.0 / 30.0, 0.0], "an empty scale stays empty (it follows z)");
    }

    /// The grid after the zoom decides: from z = 1 the scroll bars come and take room, so the rectangle is fitted to
    /// that smaller grid.
    #[test]
    fn zoom_to_rect_fits_the_grid_the_scroll_bars_leave() {
        let cell = cell_px() as f32;
        let after = |bars: bool| if bars { ([570.0, 380.0], (570, 380)) } else { ([600.0, 400.0], (600, 400)) };
        let mut v = PlaneView::default();
        assert!(v.zoom_to_rect([0.0, 0.0], [300.0, 100.0], cell, [1.0, 1.0], after));
        let u = v.fit.unwrap().upc;
        assert!(u.iter().all(|u| (u - 1.0 / 1.9).abs() < 1e-7), "570 / 300, with the bars: {u:?}");
        // A rectangle that leaves z at or under 1 shows no bars: the whole grid counts.
        let mut w = PlaneView { z: 0.5, ..PlaneView::default() };
        assert!(w.zoom_to_rect([0.0, 0.0], [300.0, 100.0], cell, [1.0, 1.0], after));
        assert_eq!((w.z, w.fit.unwrap().upc), (1.0, [0.5, 0.5]), "600 / 300 without them");
        // Right at the edge (without bars z would pass 1, with them it would not): the grid with the bars is fitted and z
        // set just past 1, so the bars do show (review of #424, Minor 2).
        let mut e = PlaneView { z: 0.52, ..PlaneView::default() };
        assert!(e.zoom_to_rect([0.0, 0.0], [300.0, 100.0], cell, [1.0, 1.0], after));
        let u = e.fit.unwrap().upc;
        assert!(e.z > 1.0 && u.iter().all(|u| (u - 1.0 / 1.9).abs() < 1e-7), "{e:?}");
    }

    /// A scale the rectangle left at 0 (no power loci then) shows the round scale of the fitted magnification, not of
    /// `z`, which the pan limits may have raised (review of #424, Minor 3).
    #[test]
    fn an_empty_scale_follows_the_fitted_magnification() {
        let cell = cell_px() as f32;
        let mut v = PlaneView { z: 1.0, ox: max_pan(600, 1.0), ..PlaneView::default() };
        assert!(v.zoom_to_rect([-290.0, 0.0], [20.0, 12.0], cell, [1.0, 0.0], grid600));
        let f = v.fit.unwrap();
        assert!((f.mag - 30.0).abs() < 1e-9 && v.z > f.mag, "z raised past the magnification for the pans: {v:?}");
        let max = [5.0, 7.0];
        assert_eq!(v.scale(600, 400, max, 1.0).upc[1], plane_scale(600, 400, f.mag, max).upc[1]);
        assert_eq!(v.scale(600, 400, max, 1.0).upc[0], f.upc[0]);
    }

    /// Rectangles drawn again and again stop growing at the ceiling, and the pans stay finite (#424).
    #[test]
    fn repeated_tiny_rectangles_stop_at_the_zoom_ceiling() {
        let cell = cell_px() as f32;
        let mut v = PlaneView::default();
        let mut grew = 0;
        for _ in 0..40 {
            let upc = v.fit.map_or([10.0, 10.0], |f| f.upc);
            if v.zoom_to_rect([300.0, 200.0], [7.0, 5.0], cell, upc, grid600) {
                grew += 1;
            }
            assert!(v.z <= ZOOM_MAX, "{v:?}");
            assert!(v.ox.abs() <= max_pan(600, v.z) && v.oy.abs() <= max_pan(400, v.z), "{v:?}");
        }
        assert!(grew > 1 && grew < 40, "it grew, then stopped: {grew} times");
        // A pan at the extremes cannot overflow.
        let mut e = PlaneView { ox: i32::MAX, ..PlaneView::default() };
        e.pan_clamped(true, i32::MAX, i32::MAX);
        assert!(!e.pan(true, i32::MAX, 5));
    }

    /// The world point at the plot's centre of a fitted view (x right, y up), in units of the Ω scale.
    fn centre_world(v: &PlaneView) -> [f64; 2] {
        let (o, u) = (v.origin_cells(), v.fit.unwrap().upc[0]);
        [-o[0] * u, o[1] * u]
    }

    /// The wheel and the zoom buttons from a fitted view: ×1.5 / ⅔ on its own scale about the plot's centre, in past
    /// the 400 px gate, out never refused, back to the round view with the pans reset at z ≤ 1 (#424).
    #[test]
    fn the_wheel_steps_a_fitted_view_by_its_own_factor() {
        let cell = f64::from(cell_px());
        let round = |_z: f64| Some(1.0);
        let mut v = PlaneView { z: 2.0, ox: 3, oy: -1, fit: Some(Fit { upc: [0.137, 0.42], sub: [0.25, -0.4], mag: 2.0 }), ..PlaneView::default() };
        let c0 = centre_world(&v);
        // The characteristics 100 units across: cell / 0.137 px per unit × 1.5 × 100 is far over 400 px, and the
        // fitted view zooms in all the same (no gate there).
        assert!(cell / 0.137 * 1.5 * 100.0 > 400.0);
        assert!(v.zoom(true, 100.0, round, 1.0, (600, 400)), "a fitted view zooms in past the 400 px gate");
        let f = v.fit.unwrap();
        assert!((f.upc[0] - 0.137 / 1.5).abs() < 1e-12 && (f.upc[1] - 0.42 / 1.5).abs() < 1e-12, "{f:?}");
        assert!((f.mag - 3.0).abs() < 1e-12 && v.z >= 3.0, "{v:?}");
        let c1 = centre_world(&v);
        assert!((c1[0] - c0[0]).abs() < 1e-12 && (c1[1] - c0[1]).abs() < 1e-12, "about the centre: {c0:?} -> {c1:?}");
        assert!(f.sub.iter().all(|s| s.abs() <= 0.5), "{f:?}");
        // Out, even with the characteristics far past the gate.
        assert!(v.zoom(false, 1e9, round, 1.0, (600, 400)));
        assert!((v.fit.unwrap().upc[0] - 0.137).abs() < 1e-12 && (v.z - 2.0).abs() < 1e-12);
        let c2 = centre_world(&v);
        assert!((c2[0] - c0[0]).abs() < 1e-12 && (c2[1] - c0[1]).abs() < 1e-12, "{c0:?} -> {c2:?}");
        assert!(v.zoom(false, 1e9, round, 1.0, (600, 400)));
        assert!(v.fit.is_some(), "z = 4/3: still the fitted view: {v:?}");
        assert!(v.zoom(false, 1e9, round, 1.0, (600, 400)));
        assert_eq!((v.fit, v.ox, v.oy), (None, 0, 0), "z = 8/9 ≤ 1: back to the round view, pans reset: {v:?}");
        assert!(v.z <= 1.0);
        // The ceiling still holds.
        let mut top = PlaneView { z: ZOOM_MAX / 1.2, fit: Some(Fit { upc: [0.1, 0.0], sub: [0.0; 2], mag: 1.0 }), ..PlaneView::default() };
        assert!(!top.zoom(true, 0.0, round, 1.0, (600, 400)), "×1.5 past 10 000: refused");
        // And a step in whose pans would need z past the ceiling is refused, not off centre.
        let mut far = PlaneView { z: ZOOM_MAX / 1.6, ox: max_pan(600, ZOOM_MAX), fit: Some(Fit { upc: [0.1, 0.0], sub: [0.0; 2], mag: 1.0 }), ..PlaneView::default() };
        let before = far;
        assert!(!far.zoom(true, 0.0, round, 1.0, (600, 400)) && far == before);
    }

    /// Small rectangles in a corner, again and again, up to the ceiling: each one's centre becomes the view's centre
    /// within half a pixel, or it is refused (review of #424: at the ceiling the pans were clamped off the centre).
    #[test]
    fn corner_rectangles_up_to_the_ceiling_stay_centred() {
        let cell = cell_px() as f32;
        let mut v = PlaneView::default();
        let (mut took, mut refused) = (0, 0);
        for _ in 0..12 {
            let upc = v.fit.map_or([1.0, 1.0], |f| f.upc);
            // The rectangle's centre 290 px right of and 195 px below the plot's centre, in a 600 × 400 grid: so near the
            // edge that the pans outgrow the limits z gives (n·z/2 cells) once z stops at the ceiling.
            let (cx, cy) = (290.0f32, 195.0f32);
            let o = v.origin_cells();
            let want = [(f64::from(cx) / f64::from(cell) - o[0]) * upc[0], -(f64::from(cy) / f64::from(cell) - o[1]) * upc[0]];
            let before = v;
            if v.zoom_to_rect([cx, cy], [16.0, 10.0], cell, upc, grid600) {
                took += 1;
                let got = centre_world(&v);
                let half_px = 0.5 / f64::from(cell) * v.fit.unwrap().upc[0];
                assert!((got[0] - want[0]).abs() <= half_px && (got[1] - want[1]).abs() <= half_px, "{want:?} -> {got:?} ({v:?})");
                assert!(v.z <= ZOOM_MAX && v.ox.abs() <= max_pan(600, v.z) && v.oy.abs() <= max_pan(400, v.z), "{v:?}");
            } else {
                refused += 1;
                assert_eq!(v, before, "a refused rectangle leaves the view");
            }
        }
        assert!(took >= 3 && refused >= 1, "it zoomed up to the ceiling, then refused: {took} / {refused}");
    }

    #[test]
    fn a_pan_stops_at_the_limit_instead_of_refusing_the_step() {
        let mut v = PlaneView { ox: 8, ..PlaneView::default() };
        assert!(v.pan_clamped(true, 5, 10));
        assert_eq!(v.ox, 10);
        assert!(!v.pan_clamped(true, 5, 10));
        assert!(v.pan_clamped(true, -30, 10));
        assert_eq!(v.ox, -10);
    }
}
