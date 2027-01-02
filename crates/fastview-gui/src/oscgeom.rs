//! Geometry of the oscillogram view: a sample-indexed horizontal scale
//! (first visible sample, a scale `f`, `px_per_sample()` = 25·k·zoom px per sample at `f = 1`; the wheel's are powers of two),
//! fixed lane heights, the per-channel min..max amplitude mapping, the time
//! ruler and the wheel zoom steps.

/// Time-axis unit (the time ruler's context menu).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimeUnit {
    Micro,
    Milli,
    Sec,
    /// Time of day from the record's start stamp.
    Absolute,
    Samples,
}

/// Pixels per sample at `f = 1.0` on this thread: 25 at 100 %, times the work-area scale `k·zoom` (display scale times
/// ribbon item 35); a printed page runs at display scale 100 % with the screen's item 35 (25 times item 35), or at exactly 25 under «Print at 100 %». Every x <-> sample mapping goes through it.
pub fn px_per_sample() -> f64 {
    25.0 * f64::from(crate::dpi::kz())
}
/// The height of a discrete row at 100 % (design §3.2, #630). Read the row height through `lanecmd::digital_row_h`
/// (scaled with the chrome), never this constant.
pub const DIGITAL_H: f32 = 24.0;
/// Default analog lane height `View/YAnalogSize`.
pub const Y_ANALOG_DEFAULT: f32 = 93.0;
/// Time ruler height at the bottom of the view (30 at 100 %, then the channel area's scale).
pub fn ruler_h() -> f32 {
    crate::dpi::zs(30.0)
}
/// Extra height of the difference band (`MenuCmd::DiffBand`) above the ruler.
pub fn diff_band_h() -> f32 {
    crate::dpi::zs(45.0)
}
/// Where the vertical visors (and, on paper, the comment moments' lines) end in the difference band over a ruler whose
/// top is `ruler_top`: above the marks' labels.
pub fn band_visor_end(ruler_top: f32) -> f32 {
    ruler_top - crate::dpi::zs(25.0)
}
/// Vertical scroll per wheel notch at 100 %.
pub const WHEEL_NOTCH_PX: f32 = 120.0;

/// A wheel delta (pixels at 100 %) in the channel area's scale: a notch moves the same share of a lane at every scale.
pub fn wheel_px(delta: f32) -> f32 {
    delta * crate::dpi::zs(WHEEL_NOTCH_PX) / WHEEL_NOTCH_PX
}

/// The width of a thin line of the channel area (a zero line, a grid line, a separator, a visor, a comment's
/// hairline, a marker's outline): whole device pixels, 1 / 2 / 2 / 2 / 2 at 100 / 150 / 165 / 175 / 200 % and 3 from
/// 250 % (design §1: `zs(1)`); where egui's points are not device pixels (off Windows at 125 %, 150 %) whole device
/// pixels all the same ([`crate::dpi::zline`], #383).
pub fn line_w() -> f32 {
    crate::dpi::zline(1.0)
}

/// A fill's rectangle on whole device pixels ([`crate::dpi::device`]): off Windows at egui's fractional scale every
/// edge rounded to the nearest device pixel's edge, so a filled run is as crisp as at one pixel a point (#383); where a
/// point is a device pixel (Windows, paper) `r` itself.
pub fn device_rect(r: eframe::egui::Rect) -> eframe::egui::Rect {
    let d = crate::dpi::device();
    if d == 1.0 {
        r
    } else {
        let snap = |v: f32| (v * d).round() / d;
        eframe::egui::Rect::from_min_max(eframe::egui::pos2(snap(r.min.x), snap(r.min.y)), eframe::egui::pos2(snap(r.max.x), snap(r.max.y)))
    }
}

/// The y (or x) to hand `px_hline` / `px_vline` so that a line `w` wide covers the pixel rows `y.floor() ..` (for
/// `w == 1` the coordinate itself, as before the scaling): the line is centred on its coordinate.
pub fn px_at(y: f32, w: f32) -> f32 {
    if w == 1.0 {
        y
    } else {
        y.floor() + w / 2.0
    }
}

/// The y to draw the border of a lane ending at `end` by, a line `w` wide: its last rows. Off Windows at egui's
/// fractional scale they are the `w` device pixels ending where the rule at `end` starts, so the last lane's border
/// merges into the rule: `px_at` steps back in points, 1.25 or 1.75 pixels, and left an empty row between (#635).
pub fn lane_border_y(end: f32, w: f32) -> f32 {
    let d = crate::dpi::device();
    if d == 1.0 {
        px_at(end - w, w)
    } else {
        (end * d).round() / d - w / 2.0
    }
}

/// The fit scale at the current work-area scale: start at 1.0 and halve while
/// `width / (n·px_per_sample()) < f` — the largest power of two that shows the whole record (the zoom-out's limit).
pub fn fit_scale(width: f32, n: usize) -> f64 {
    fit_scale_at(width, n, px_per_sample())
}

/// [`fit_scale`] at `pps` pixels per sample at `f = 1` (25 at 100 %).
pub fn fit_scale_at(width: f32, n: usize, pps: f64) -> f64 {
    let ratio = f64::from(width) / (n.max(1) as f64 * pps);
    let mut f = 1.0f64;
    while ratio < f && f > 1e-12 {
        f *= 0.5;
    }
    f
}

/// Windows' window metrics at a system DPI (GetSystemMetrics), which fix how a default MDI child
/// is sized and how wide the view's scroll bars are (#147, #45). Measured on Windows at 96, 120,
/// 144, 168 and 192 dpi (SM_CXSIZEFRAME, SM_CXPADDEDBORDER, SM_CYCAPTION, SM_CXVSCROLL): the
/// system DPI's, in physical pixels — the view's layout is system-DPI aware, so none of them scale
/// with anything else. All five points follow, with Windows' MulDiv rounding: the caption
/// `MulDiv(22, dpi, 96) + 1`, the sizing frame `MulDiv(1, dpi, 96) + 3`, the padded border
/// `MulDiv(4, dpi, 96)`, the scroll bar `MulDiv(17, dpi, 96)`; any other dpi uses them too.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WinMetrics {
    pub caption: f32,
    pub size_frame: f32,
    pub padded: f32,
    pub scroll: f32,
}

impl WinMetrics {
    pub fn at(dpi: u32) -> WinMetrics {
        let md = |v: i32| crate::dpi::mul_div(v, dpi as i32, 96) as f32;
        WinMetrics { caption: md(22) + 1.0, size_frame: md(1) + 3.0, padded: md(4), scroll: md(17) }
    }

    /// One side of a window's sizing border (SM_CXSIZEFRAME + SM_CXPADDEDBORDER: 8 px at 100 %).
    pub fn border(&self) -> f32 {
        self.size_frame + self.padded
    }

    /// The cascade step of a default MDI child (SM_CYCAPTION + SM_CYSIZEFRAME − 1: 26 px at 100 %).
    pub fn step(&self) -> f32 {
        self.caption + self.size_frame - 1.0
    }
}

/// The shortest view (its client after the horizontal bar) that shows a vertical scroll bar: 74 px at 100 %
/// (#175: resizing the frame step by step, the bar appears when the view goes from 73 to 74 px high, with lanes
/// far taller than the view; none below). Not scaled: 74 client rows above the horizontal bar at 100 / 125 / 150 %
/// each time (#175; the view paints in device pixels at every scale). The smallest lane's 70 px plus an edge of
/// the view is only how the number looks, not its rule.
#[cfg(test)]
pub const VBAR_FLOOR: f32 = 74.0;

/// [`VBAR_FLOOR`] at the system DPI: 75 at exactly 175 % (168 dpi), 74 at every other scale, measured or not (#285:
/// with the first-run frame stepped 1 px at a time, the bar at 175 % appears at a frame height 1 px later than the
/// 74 px floor gives, with the view the same height at that frame; at 125 % it is 74).
pub fn vbar_floor() -> f32 {
    if crate::dpi::dpi() == 168 { 75.0 } else { 74.0 }
}

/// The width the view measures for its first zoom (the view's client rectangle when it is first laid out), from
/// the MDI client `area_w` × `area_h`, the lanes' total height
/// `lanes_h`, the ruler band's `band` (30, 75 with the difference band) and the system DPI's
/// window metrics `m`.
///
/// Windows places a new MDI child with CW_USEDEFAULT at the MDI client less one cascade step
/// ([`WinMetrics::step`]: Wine's `MDI_CalcDefaultChildPos`, and measured on Windows with a plain
/// MDICLIENT at 96 / 120 / 144 / 168 / 192 dpi) per three steps of its height; the child's frame
/// takes two sizing borders across (16 px at 100 %) and, below its caption, the same again, the
/// view's own edge 4 (2 · SM_CXEDGE, never scaled). The view's vertical scroll bar is already
/// there when the zoom is measured if it has something to scroll: measured with a window-event
/// log, the view's client went 442 → 442 × 195 (the horizontal bar) → 425 (the
/// vertical one) on a maximised start at 100 %, and 184 → 184 × 54 (the horizontal bar only) on a
/// first run's small frame. Its height there, 54 px, is under the floor ([`VBAR_FLOOR`], pinned
/// by resizing the frame, #175). Above the floor it is the
/// view's own scroll-bar rule: the lanes taller than the view (after its
/// horizontal bar) less the ruler band plus 2 — at 125 %: one lane (93 px) in a view 166
/// high, the band 75 (the difference band shown), is exactly at the limit and shows no bar; at 150 % in 148 it does. On a first
/// run's small frame the bar is also missing at 125 % / 150 % (the view 9 / 0 px high after its
/// horizontal bar), opened from the command line or in the running program with the frame shown:
/// not the frame's visibility.
///
/// At 125 % / 150 % (measured: first run 230 × 113 → view 176 wide, 229 × 86 → 203;
/// maximised 568 × 334 → 450 and 571 × 310 → 469 before the bar; a synthetic record's first zoom
/// at 150 % showed the bar counted in the maximised case, 469 − 26 = 443, and not in the first
/// run's 203) the rule is the same with the metrics of that DPI.
pub fn view_width_at_creation(area_w: f32, area_h: f32, lanes_h: f32, band: f32, m: WinMetrics) -> f32 {
    let step = m.step();
    let k = (area_h / (3.0 * step)).floor();
    let child_h = area_h - step * k;
    // The view: the child's frame (the borders and the caption) and its own edge (4), then the
    // horizontal bar.
    let view_h = child_h - m.caption - 2.0 * m.border() - 4.0 - m.scroll;
    let vbar = view_h >= vbar_floor() && lanes_h > view_h - band + 2.0;
    (area_w - step * k - 2.0 * m.border() - 4.0 - if vbar { m.scroll } else { 0.0 }).max(1.0)
}

/// The narrowest plot a record's opening scale is made for, in px at 100 %: in a narrower one it follows the pane (#620).
pub const USABLE_PLOT: f32 = 300.0;

/// The width a record's opening scale is worked out for: `creation` ([`view_width_at_creation`]), but the `plot` it is
/// drawn in where that measure says next to nothing (a narrow, high area leaves it a pixel): the record then fills the
/// plot instead of a stroke at its left (#620).
pub fn opening_width(creation: f32, plot: f32) -> f32 {
    if creation < plot / 2.0 { plot } else { creation }
}

/// Initial scale of a new view: the stored `View/XScale`, by default twice the fit scale at 25 px a sample
/// (the 100 % fit, whatever the work-area scale: a fresh view's scale does not depend on it; the printed page follows the scale the view has).
pub fn initial_scale(stored: Option<f64>, width: f32, n: usize) -> f64 {
    stored.unwrap_or_else(|| 2.0 * fit_scale_at(width, n, 25.0))
}

/// The fewest steps from one sample to the next that a view shows at a scale over the wheel's. With four, five samples, a curve
/// still has its bend, and the scroll bar, its page and the arrow keys have whole samples to go by.
pub const CLOSEST_STEPS: usize = 4;

/// The scale of a stretch of `steps` steps in a plot `plot` wide: its first sample is on the first column of pixels, its last
/// one on the last, where the line of a visor is still seen.
pub fn stretch_scale(plot: f32, steps: usize) -> f64 {
    // (A quarter of a pixel, for the curves round the place and the visors cut it.)
    let last = f64::from((plot - line_w()).floor().max(1.0)) + 0.25;
    last / (steps.max(1) as f64 * px_per_sample())
}

/// The first sample and the steps of a view of the samples `a..=b` of `n`: these, or at the closest [`CLOSEST_STEPS`], as many more
/// on both sides of them but where the record ends.
pub fn closest_stretch(a: usize, b: usize, n: usize) -> (usize, usize) {
    let (own, all) = (b.saturating_sub(a), n.saturating_sub(1));
    let least = CLOSEST_STEPS.min(all);
    if own >= least {
        return (a, own);
    }
    let steps = (least + (least - own) % 2).min(all);
    (a.saturating_sub((steps - own) / 2).min(all - steps), steps)
}

/// The scale a plot `plot` wide shows a record of `n` samples with that is kept at the scale `f`: one over those of a record just
/// opened (2 at most) only so large that [`CLOSEST_STEPS`] fit. So a view stays one where the pane is narrower than it was.
pub fn shown_scale(f: f64, plot: f32, n: usize) -> f64 {
    const OPENED: f64 = 2.0;
    if f <= OPENED { f } else { f.min(stretch_scale(plot, closest_stretch(0, 0, n).1).max(OPENED)) }
}

/// Samples in view: `(width − left)/25/f − 1`.
pub fn visible_count(width: f32, left: f32, f: f64) -> usize {
    let v = (f64::from(width - left) / px_per_sample() / f).floor() - 1.0;
    if v > 0.0 {
        v as usize
    } else {
        0
    }
}

/// The largest first sample the horizontal bar reaches: `n − visible` (0 when it all fits). The bar update
/// pulls the first sample down to it, the bar's own steps and thumb stop at it (first =
/// ⌊(N − V)·pos / 10000⌋, pos at most 10000), and the bar shows only while `N > V`. The last screen then shows one
/// column past the last sample: a 60-sample record puts the first sample at 45 with 15 in view (#291).
pub fn max_first(n: usize, visible: usize) -> usize {
    n.saturating_sub(visible)
}

/// The zoom-out's own clamp: `n − T − 1` for `T = visible + 1` the whole columns of the new
/// scale (the bar update that follows only lowers the first sample to [`max_first`], which this stays under).
pub fn zoom_out_max_first(n: usize, visible: usize) -> usize {
    n.saturating_sub(visible + 2)
}

/// [`x_of`] with the pixels per sample at this `f` (`px_per_sample() * f`) hoisted out of a per-sample loop.
pub fn x_at(k: f64, first: usize, ppf: f64, left: f32) -> f32 {
    left + ((k - first as f64) * ppf).round() as f32
}

/// x of sample `k`: `left + round((k − first)·px_per_sample()·f)`.
pub fn x_of(k: f64, first: usize, f: f64, left: f32) -> f32 {
    left + ((k - first as f64) * px_per_sample() * f).round() as f32
}

/// Sample under `x`, rounded to the nearest (ties up).
pub fn sample_at(x: f32, first: usize, f: f64, left: f32) -> i64 {
    (f64::from(x - left) / (px_per_sample() * f) + first as f64 + 0.5).floor() as i64
}

/// Ctrl+wheel up (`Command::ZoomX(true)`): `f ×2` while below 1.0, anchored on a visor:
/// `first' = c − (c − first)/2`. A scale over a half (a stretch of time shown, a merge) grows to 1.0.
pub fn zoom_in(f: f64, first: usize, anchor: Option<usize>) -> (f64, usize) {
    if f >= 1.0 {
        return (f, first);
    }
    if f > 0.5 {
        return (1.0, anchor.map_or(first, |c| (c as f64 - (c as f64 - first as f64) * f).round().max(0.0) as usize));
    }
    let first = match anchor {
        // Signed integer arithmetic (the anchor may be left of `first`).
        Some(c) => (c as i64 - (c as i64 - first as i64) / 2).max(0) as usize,
        None => first,
    };
    (f * 2.0, first)
}

/// Ctrl+wheel down (`Command::ZoomX(false)`): `f ÷2`, not below the fit scale, to which a scale less than twice as large goes:
/// `first' = 2·first − c`.
pub fn zoom_out(f: f64, fit: f64, first: usize, anchor: Option<usize>) -> (f64, usize) {
    if f <= fit {
        return (f, first);
    }
    if f / 2.0 < fit {
        return (fit, anchor.map_or(first, |c| (c as f64 - (c as f64 - first as f64) * f / fit).round().max(0.0) as usize));
    }
    let first = match anchor {
        Some(c) => (2 * first).saturating_sub(c),
        None => first,
    };
    (f / 2.0, first)
}

/// Alt+wheel (`Command::ZoomY`): the analog lane height ×1.3 (below 500) or
/// ÷1.3 (above 70), rounded.
pub fn lane_zoom(y: f32, grow: bool) -> f32 {
    if grow && y < 500.0 {
        (y * 1.3).round()
    } else if !grow && y > 70.0 {
        (y / 1.3).round()
    } else {
        y
    }
}

/// Value → y in a lane: `top + h − 5 − round((v − min)(h − 10)/(max − min))`,
/// the lane middle when the range is empty.
/// Where a level line sits: `draw` for the painter, `hit` for the hit test
/// and the info box (`None`: off-screen, never hit).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LevelY {
    pub draw: f32,
    pub hit: Option<f32>,
}

/// A level-line comment's y: `t = (v − lo)/(hi − lo)` only for
/// lo ≤ v ≤ hi (else neither drawn nor hit); `y = trunc(top + h − 5 −
/// (h − 10)·f)` — the whole expression truncated — with f = t, or on a
/// digital lane 1 when t > 0.5 else 0. The hit test and the info
/// anchor take the unsnapped t. An empty window (hi = lo) makes
/// t = 0/0: an analog line lands off-screen, a digital one is drawn at the
/// bottom (NaN does not exceed 0.5) and cannot be hit.
pub fn level_y(v: f64, top: f32, h: f32, lo: f64, hi: f64, digital: bool) -> Option<LevelY> {
    if !(lo <= v && v <= hi) {
        return None;
    }
    let t = (v - lo) / (hi - lo);
    let (m5, m10) = (crate::dpi::zs(5.0), crate::dpi::zs(10.0));
    let y = |f: f64| (!f.is_nan()).then(|| top + (f64::from(h) - f64::from(m5) - f64::from(h - m10) * f).trunc() as f32);
    let hit = y(t);
    let draw = if digital { y(if t > 0.5 { 1.0 } else { 0.0 }) } else { hit };
    Some(LevelY { draw: draw?, hit })
}

/// A digital channel's display window (kind ≠ 0): both ends
/// start at the first raw sample; a later 0 sets the low end to 0, a later
/// 1 the high end to 1 (the invert flag does not enter).
pub fn digital_window(raw: &[bool]) -> (f64, f64) {
    let Some(&first) = raw.first() else { return (0.0, 0.0) };
    let f = if first { 1.0 } else { 0.0 };
    let (mut lo, mut hi) = (f, f);
    for &b in &raw[1..] {
        if b {
            hi = 1.0;
        } else {
            lo = 0.0;
        }
    }
    (lo, hi)
}

/// The lane margins `value_y` keeps top and bottom (5 and 10 at 100 %), scaled once: read the thread-local scale once per
/// lane or frame, not once per sample (`value_y_m`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ValueMargins {
    pub m5: f32,
    pub m10: f32,
}

impl ValueMargins {
    pub fn now() -> Self {
        Self { m5: crate::dpi::zs(5.0), m10: crate::dpi::zs(10.0) }
    }
}

pub fn value_y(v: f64, top: f32, h: f32, min: f64, max: f64) -> f32 {
    value_y_m(v, top, h, min, max, ValueMargins::now())
}

/// [`value_y`] with the margins given: the per-sample paths compute them once per lane.
#[inline]
pub fn value_y_m(v: f64, top: f32, h: f32, min: f64, max: f64, m: ValueMargins) -> f32 {
    // A NaN sample is placed as an infinite one: the lane painter converts the scaled offset with a truncation
    //  that gives the same indefinite integer for NaN and for
    // infinity, and no test of NaN lies between it and the Polyline / Ellipse calls.
    // (A lane of nothing but NaN draws nothing at all: a lane-level rule, see `lanes::draw_series`'s callers.)
    let ValueMargins { m5, m10 } = m;
    if max <= min {
        // The lane's middle in whole pixels (a flat channel of a 93 px
        // lane on its row 46, not 46.5).
        return top + (h / 2.0).floor();
    }
    let off = (v - min) * f64::from(h - m10) / (max - min);
    if !off.is_finite() {
        // An infinite value, or one on an infinite range (a zero ratio, #170): a float-to-int conversion
        // gives the "indefinite" 0x80000000, the row it makes wraps back to the baseline in GDI's
        // 16-bit coordinates, so the points sit on the lane's lowest row.
        return top + h - m5;
    }
    top + h - m5 - round_half_up(off) as f32
}

/// Inverse of [`value_y`].
pub fn y_value(y: f32, top: f32, h: f32, min: f64, max: f64) -> f64 {
    let (m5, m10) = (crate::dpi::zs(5.0), crate::dpi::zs(10.0));
    if max == min || h <= m10 {
        return min;
    }
    let off = f64::from(top + h - m5 - y);
    if max < min {
        // A lane without a finite sample: the window is still (DBL_MAX, -DBL_MAX); the row is divided by
        // (h - 10) / (max - min) and the span overflows to minus infinity (#244).
        return off / (f64::from(h - m10) / (max - min)) + min;
    }
    min + off * (max - min) / f64::from(h - m10)
}

/// The range a channel is drawn in when it is not its own (the rectangle zoom, the display limits): its ends in the
/// units of the channel's stored samples and its kind, the display mode when it was made: 0 instantaneous, 1 RMS,
/// 2 first harmonic. What it is in the shown values: [`crate::limits`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Window {
    pub lo: f64,
    pub hi: f64,
    pub kind: u8,
}

/// The range of the lane fractions `a < b` (from the lane top) of the
/// range `[lo, hi]`; `None` unless `0 ≤ a < 1`, `0 < b ≤ 1`.
pub fn window_from_fractions(lo: f64, hi: f64, a: f64, b: f64) -> Option<(f64, f64)> {
    ((0.0..1.0).contains(&a) && b > 0.0 && b <= 1.0 && a < b).then_some(((1.0 - b) * (hi - lo) + lo, hi - (hi - lo) * a))
}

impl Window {
    /// The window's ends, adapted when the display mode changed since it was made: an instantaneous window shown as
    /// RMS/harmonic is `[0, max |·|]`, an RMS/harmonic window shown instantaneous is `±1.5·hi`.
    pub fn in_mode(self, instantaneous: bool) -> (f64, f64) {
        match (self.kind, instantaneous) {
            (0, false) => (0.0, self.lo.abs().max(self.hi.abs())),
            (1.., true) => (-1.5 * self.hi, 1.5 * self.hi),
            _ => (self.lo, self.hi),
        }
    }
}

/// One ruler tick: x, length, and whether it carries a label (every `label_stride()`-th).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tick {
    pub i: usize,
    pub x: f32,
    pub len: f32,
    pub labelled: bool,
}

/// Every how many ticks a label stands: every 4th, at every scale (the pitch of the ticks and the labels grow together
/// with the work-area scale, so the ruler looks the same at 100 % and at 165 % x 150 %).
pub fn label_stride() -> usize {
    4
}

/// The pitch of the ruler's ticks in pixels: 25 at f = 1 and 100 %, times the work-area scale (exact, not rounded: the
/// sample mapping keeps its fractions).
pub fn tick_pitch() -> f32 {
    25.0 * crate::dpi::kz()
}

/// The length of the `i`-th tick from a labelled one: 10 / 5 / 7 / 5 at 100 %.
pub fn tick_len(i: i64) -> f32 {
    crate::dpi::zs(match i.rem_euclid(4) {
        0 => 10.0,
        2 => 7.0,
        _ => 5.0,
    })
}

/// Ticks every [`tick_pitch`] pixels from the stats panel edge: length 10 / 5 / 7 / 5, a
/// label on every `label_stride()`-th.
pub fn ruler_ticks(left: f32, width: f32) -> Vec<Tick> {
    let stride = label_stride();
    let pitch = tick_pitch();
    let n = ((width - left).max(0.0) / pitch) as usize;
    (0..=n)
        .map(|i| Tick {
            i,
            x: left + (pitch * i as f32).round(),
            len: tick_len(i as i64),
            labelled: i % stride == 0,
        })
        .collect()
}

/// The grid's x positions: the labelled major ticks of the ruler (design §3.4, as drawn), the plot's own edge left out.
pub fn grid_xs(left: f32, width: f32) -> Vec<f32> {
    ruler_ticks(left, width).into_iter().filter(|t| t.labelled && t.i > 0 && t.x < width).map(|t| t.x).collect()
}

/// The place of ruler tick `i` among the samples, [`tick_pitch`] pixels from one to the next: `first + i/f`, between two samples
/// at a scale of which a tick is no whole number of them.
pub fn tick_place(first: usize, i: usize, f: f64) -> f64 {
    first as f64 + i as f64 / f
}

/// An integer with spaces between thousands groups (`-12 345`).
pub fn group_thousands(v: i64) -> String {
    let digits = v.unsigned_abs().to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(' ');
        }
        out.push(c);
    }
    if v < 0 {
        format!("-{out}")
    } else {
        out
    }
}

/// The view's rounding: `floor(x)` when it is
/// less than ½ away, else `ceil(x)` — halves go up, also when negative.
pub fn round_half_up(x: f64) -> i64 {
    let f = x.floor();
    if (f - x).abs() < 0.5 {
        f as i64
    } else {
        x.ceil() as i64
    }
}

/// Whole microseconds of `t` seconds (the labels take sample times as
/// integer µs).
pub fn micros(t: f64) -> i64 {
    (t * 1e6).round() as i64
}

/// A time of day `x` seconds as `%02d:%02d:%02d.%03d`: hours modulo 24, whole minutes and seconds, then the
/// fraction in rounded milliseconds (which can print as 1000).
pub fn time_of_day_text(x: f64) -> String {
    let whole = x.floor() as i64;
    let mins = whole.div_euclid(60);
    let s = x - (mins * 60) as f64;
    let ms = round_half_up((s - s.floor()) * 1000.0);
    format!("{:02}:{:02}:{:02}.{:03}", mins.div_euclid(60).rem_euclid(24), mins.rem_euclid(60), s.floor() as i64, ms)
}

/// A ruler label: time `t` (seconds) and sample `k`, both relative to the
/// trigger, in the ruler unit; the unit follows every label
/// (design §3.4, "value unit" under each major tick). `start_tod` = the record's start time of day for
/// «Абсолютний час», which has no unit.
pub fn ruler_label(unit: TimeUnit, t: f64, k: i64, start_tod: f64) -> String {
    let (text, suffix) = match unit {
        TimeUnit::Micro => (group_thousands(micros(t)), format!(" {}", crate::i18n::tr("unit-us"))),
        TimeUnit::Milli => (group_thousands(round_half_up(micros(t) as f64 / 1000.0)), format!(" {}", crate::i18n::tr("unit-ms"))),
        TimeUnit::Sec => (if t.abs() < 0.0005 { "0.000".to_string() } else { format!("{t:.3}") }, format!(" {}", crate::i18n::tr("unit-s"))),
        TimeUnit::Absolute => (time_of_day_text(start_tod + micros(t) as f64 / 1e6), String::new()),
        TimeUnit::Samples => (format!("{}", k + 1), String::new()),
    };
    format!("{text}{suffix}")
}

/// A marker's label in the difference band (not a difference):
/// plain numbers without unit or grouping — µs `%i`, ms rounded `%i`, s
/// `%.3f`, the absolute time of day, samples `k + 1`.
pub fn mark_label(unit: TimeUnit, t: f64, k: i64, start_tod: f64) -> String {
    match unit {
        TimeUnit::Micro => micros(t).to_string(),
        TimeUnit::Milli => round_half_up(micros(t) as f64 / 1000.0).to_string(),
        TimeUnit::Sec => format!("{:.3}", micros(t) as f64 / 1e6),
        TimeUnit::Absolute => time_of_day_text(start_tod + micros(t) as f64 / 1e6),
        TimeUnit::Samples => (k + 1).to_string(),
    }
}

/// The |Δt| label between two band markers: as [`mark_label`] but samples are the plain count and the
/// absolute mode prints the span `h:mm:ss.mmm` from rounded milliseconds
/// (hours not wrapped).
pub fn diff_label(unit: TimeUnit, dt: f64, dk: i64) -> String {
    match unit {
        TimeUnit::Absolute => {
            let ms = round_half_up(micros(dt) as f64 / 1000.0);
            let s = ms.div_euclid(1000);
            format!("{:02}:{:02}:{:02}.{:03}", s / 3600, (s / 60) % 60, s % 60, ms.rem_euclid(1000))
        }
        TimeUnit::Samples => dk.to_string(),
        u => mark_label(u, dt, 0, 0.0),
    }
}

/// The status-bar V difference in absolute mode: `%02d.%03d` = seconds within the minute (the minutes are
/// dropped) and rounded milliseconds.
pub fn status_abs_diff(dt: f64) -> String {
    let mins = dt.floor() as i64 / 60;
    let s = dt - (mins * 60) as f64;
    format!("{:02}.{:03}", s.floor() as i64, round_half_up((s - s.floor()) * 1000.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fit_is_the_largest_power_of_two_showing_the_record() {
        // 1000 px for 400 samples: 1000/(400·25) = 0.1 → f = 1/16.
        assert_eq!(fit_scale(1000.0, 400), 0.0625);
        assert_eq!(fit_scale(1000.0, 10), 1.0);
        assert_eq!(initial_scale(None, 1000.0, 400), 0.125);
        assert_eq!(initial_scale(Some(0.5), 1000.0, 400), 0.5);
        // On a 1552 × 955 MDI area (one lane: no vertical bar) the view measured 1212.5…1225 px at
        // its creation (388 samples open at 0.25, 392 at 0.125); the rule gives 1220.
        let w = view_width_at_creation(1552.0, 955.0, 170.0, 30.0, WinMetrics::at(96));
        assert_eq!(w, 1220.0);
        assert_eq!((initial_scale(None, w, 388), initial_scale(None, w, 392)), (0.25, 0.125));
    }

    /// A first run's default frame (230 × 140 MDI area, synthetic records of 1250 Hz): 235 samples
    /// open at 0.0625, 236 at 0.03125 — the width is 184, not 189 (#69: at 189 the record opened twice as
    /// wide, so a click at a given point put В1 at another sample).
    #[test]
    fn a_default_frames_first_view_zoom_fits_its_54_px_view() {
        let w = view_width_at_creation(230.0, 140.0, 670.0, 30.0, WinMetrics::at(96));
        assert_eq!(w, 184.0, "a 54 px view shows no vertical bar");
        assert_eq!((initial_scale(None, w, 235), initial_scale(None, w, 236)), (0.0625, 0.03125));
    }

    /// #175 (100 %): stepping the frame height one pixel at a time, the view's vertical bar
    /// appears when the view (after its horizontal bar) goes from 73 to 74 px high — with lanes far taller than
    /// the view — and is never there below; the same floor decides the first zoom's width.
    #[test]
    fn the_vertical_bar_needs_a_view_74_px_high() {
        let m = WinMetrics::at(96);
        // Two cascade steps down (a default child is placed at the MDI client less one step per three of its height).
        let area_h = |view_h: f32| view_h + m.caption + 2.0 * m.border() + 4.0 + m.scroll + 2.0 * m.step();
        let w = |view_h: f32| view_width_at_creation(300.0, area_h(view_h), 670.0, 30.0, m);
        assert_eq!(w(74.0) + m.scroll, w(73.0), "a bar from 74 px, none at 73");
        assert_eq!(w(54.0), w(73.0));
        assert_eq!(w(100.0), w(74.0), "the bar stays above the floor");
        assert_eq!(VBAR_FLOOR, 74.0);
        for (d, f) in [(96, 74.0), (120, 74.0), (144, 74.0), (156, 74.0), (168, 75.0), (180, 74.0), (192, 74.0), (216, 74.0), (240, 74.0), (288, 74.0)] {
            crate::dpi::set(d);
            assert_eq!(vbar_floor(), f, "{d} dpi");
        }
        crate::dpi::set(96);
    }

    /// #69, a frame restored maximised on 1280 × 800 (the MDI area 566 × 359, the record
    /// on the command line or opened in the running program): 266 samples open at 0.125, 274 at 0.0625
    /// (a width of 415.6…428.1, the view's vertical bar included); 445 px (an earlier version)
    /// opened 274 at 0.125.
    #[test]
    fn a_maximised_starts_first_view_zoom_counts_the_vertical_bar() {
        let w = view_width_at_creation(566.0, 359.0, 670.0, 30.0, WinMetrics::at(96));
        assert_eq!(w, 425.0, "the view's width from a window-event log");
        assert!((415.6..428.1).contains(&w), "{w}");
        // A record that fits the view's height has no bar: 17 px wider.
        assert_eq!(view_width_at_creation(566.0, 359.0, 70.0, 30.0, WinMetrics::at(96)), w + 17.0);
        assert_eq!((initial_scale(None, w, 266), initial_scale(None, w, 274)), (0.125, 0.0625));
    }

    /// #147, #45: at 125 % / 150 % the default MDI child's cascade step, borders and the view's
    /// bars are the system DPI's metrics (GetSystemMetrics measured on Windows), not the 100 % ones.
    #[test]
    fn window_metrics_follow_the_system_dpi() {
        let step = |d| WinMetrics::at(d).step();
        // Measured with a plain MDICLIENT and a CW_USEDEFAULT child: 26, 32, 38, 44 (168), 49.
        assert_eq!((step(96), step(120), step(144), step(168), step(192)), (26.0, 32.0, 38.0, 44.0, 49.0));
        let m = WinMetrics::at(144);
        assert_eq!((m.border(), m.caption, m.scroll), (11.0, 34.0, 26.0));
        // The measured table (caption, sizing frame, padded border, scroll bar).
        for (dpi, c, f, p, s) in [(96, 23.0, 4.0, 4.0, 17.0), (120, 29.0, 4.0, 5.0, 21.0), (144, 34.0, 5.0, 6.0, 26.0), (168, 40.0, 5.0, 7.0, 30.0), (192, 45.0, 5.0, 8.0, 34.0)] {
            assert_eq!(WinMetrics::at(dpi), WinMetrics { caption: c, size_frame: f, padded: p, scroll: s }, "dpi {dpi}");
        }
        // MulDiv rounds half away from zero: 22 * 216 / 96 = 49.5, 1 * 240 / 96 = 2.5.
        assert_eq!(WinMetrics::at(216).caption, 51.0);
        assert_eq!(WinMetrics::at(240).size_frame, 6.0);
        // A custom scale (110 % = 106 dpi).
        assert_eq!(WinMetrics::at(106), WinMetrics { caption: 25.0, size_frame: 4.0, padded: 4.0, scroll: 19.0 });
    }

    /// The first zoom at 150 % (measured, synthetic records of 1250 Hz): a first run's
    /// 229 × 86 MDI area gives a view 203 wide (60 samples open at 0.25, the view's 26 px height
    /// shows no bar), a maximised start's 571 × 310 one 443 after the vertical bar (146 samples
    /// open at 0.125; 469 would open them at 0.25). With the 100 % metrics the widths were 184 and 452.
    #[test]
    fn the_first_zoom_at_150_percent_uses_that_dpis_metrics() {
        let m = WinMetrics::at(144);
        let first = view_width_at_creation(229.0, 86.0, 670.0, 30.0, m);
        assert_eq!(first, 203.0);
        assert_eq!(initial_scale(None, first, 60), 0.25);
        let max = view_width_at_creation(571.0, 310.0, 93.0, 75.0, m);
        assert_eq!(max, 443.0);
        assert_eq!(initial_scale(None, max, 146), 0.125);
        assert_eq!(view_width_at_creation(571.0, 310.0, 70.0, 30.0, m), 469.0, "no bar for lanes that fit");
        assert_eq!(initial_scale(None, view_width_at_creation(229.0, 86.0, 670.0, 30.0, WinMetrics::at(96)), 60), 0.125, "the 100 % metrics");
    }

    /// And at 125 % (from a window-event log): a first run's 230 × 113 area is cut by one
    /// 32 px step, the view 176 wide before its bars; a maximised 568 × 334 one by three, 450
    /// before the vertical bar (21 px), 429 after.
    #[test]
    fn the_first_view_at_125_percent_is_cut_by_the_scaled_steps() {
        let m = WinMetrics::at(120);
        assert_eq!(view_width_at_creation(230.0, 113.0, 670.0, 30.0, m), 176.0);
        assert_eq!(view_width_at_creation(568.0, 334.0, 670.0, 30.0, m), 429.0);
        assert_eq!(view_width_at_creation(568.0, 334.0, 70.0, 30.0, m), 450.0);
        // One lane (93 px, band 75) in the 166 px the view has left: exactly at the limit, no bar
        // (the view stays 450 wide and opens 140 samples at 0.25); a pixel more,
        // the bar.
        assert_eq!(view_width_at_creation(568.0, 334.0, 93.0, 75.0, m), 450.0);
        assert_eq!(view_width_at_creation(568.0, 334.0, 94.0, 75.0, m), 429.0);
        assert_eq!(initial_scale(None, 450.0, 140), 0.25);
    }

    #[test]
    fn sample_x_round_trip_and_visible_count() {
        let (first, f, left) = (100, 0.25, 125.0);
        assert_eq!(x_of(104.0, first, f, left), 150.0);
        assert_eq!(sample_at(150.0, first, f, left), 104);
        assert_eq!(sample_at(156.0, first, f, left), 105, "6.25 px = half a sample: ties up");
        assert_eq!(visible_count(1125.0, 125.0, 0.25), 159);
        assert_eq!(max_first(1000, 159), 841);
        assert_eq!(max_first(100, 159), 0);
        assert_eq!(zoom_out_max_first(1000, 159), 839);
        assert_eq!(zoom_out_max_first(100, 159), 0);
    }

    #[test]
    fn ctrl_wheel_zoom_is_anchored_on_the_vizir() {
        assert_eq!(zoom_in(0.25, 100, Some(300)), (0.5, 200));
        assert_eq!(zoom_out(0.5, 0.0625, 200, Some(300)), (0.25, 100));
        assert_eq!(zoom_in(1.0, 100, Some(300)), (1.0, 100), "never above 25 px/sample");
        assert_eq!(zoom_out(0.0625, 0.0625, 100, Some(300)), (0.0625, 100), "never below fit");
        assert_eq!(zoom_in(0.25, 100, None), (0.5, 100), "no візир: left edge stays");
        // From a scale that is no power of two to the largest and to the fit one, about the visor; over the largest nothing.
        assert_eq!(zoom_in(0.8, 100, Some(300)), (1.0, 140));
        assert_eq!(zoom_out(0.1, 0.0625, 200, Some(300)), (0.0625, 140));
        assert_eq!(zoom_out(0.1, 0.0625, 200, None), (0.0625, 200));
        assert_eq!((zoom_in(3.0, 100, Some(300)), zoom_out(3.0, 0.0625, 100, Some(102))), ((3.0, 100), (1.5, 98)));
        assert_eq!(zoom_out(0.05, 0.0625, 100, None), (0.05, 100), "below fit");
    }

    #[test]
    fn a_stretch_fills_the_plot_and_keeps_a_few_samples() {
        for (plot, steps) in [(1000.0, 40), (1000.0, 4), (873.0, 7), (640.0, 100_000), (1.0, 4), (0.0, 1)] {
            let px = stretch_scale(plot, steps) * px_per_sample() * steps as f64;
            let last = f64::max(f64::from(plot) - 1.0, 1.0);
            assert_eq!((px.round(), px.trunc()), (last, last), "{steps} in {plot}");
        }
        assert_eq!(closest_stretch(100, 140, 1000), (100, 40));
        assert_eq!(closest_stretch(100, 104, 1000), (100, 4));
        assert_eq!([closest_stretch(100, 103, 1000), closest_stretch(100, 102, 1000), closest_stretch(100, 101, 1000)], [(99, 5), (99, 4), (98, 5)], "in the middle");
        assert_eq!([closest_stretch(0, 1, 1000), closest_stretch(998, 999, 1000)], [(0, 5), (994, 5)], "within the record");
        assert_eq!([closest_stretch(0, 1, 3), closest_stretch(1, 2, 3), closest_stretch(0, 0, 1), closest_stretch(0, 0, 0)], [(0, 2), (0, 2), (0, 0), (0, 0)], "a short record");
        assert_eq!((shown_scale(2.0, 10.0, 1000), shown_scale(0.3, 10.0, 1000)), (2.0, 0.3), "an opened record's scale is left");
        assert_eq!((shown_scale(50.0, 1000.0, 1000), shown_scale(5.0, 1000.0, 1000)), (stretch_scale(1000.0, 4), 5.0));
    }

    #[test]
    fn lane_zoom_steps_by_1_3_within_70_500() {
        assert_eq!(lane_zoom(93.0, true), 121.0);
        assert_eq!(lane_zoom(93.0, false), 72.0);
        assert_eq!(lane_zoom(72.0, false), 55.0, "applied while above 70");
        assert_eq!(lane_zoom(55.0, false), 55.0);
        assert_eq!(lane_zoom(510.0, true), 510.0);
    }

    #[test]
    fn amplitude_maps_min_max_with_5px_margins() {
        assert_eq!(value_y(-2.0, 100.0, 93.0, -2.0, 6.0), 188.0);
        assert_eq!(value_y(6.0, 100.0, 93.0, -2.0, 6.0), 105.0);
        assert_eq!(value_y(3.0, 100.0, 93.0, 3.0, 3.0), 146.0, "flat channel: lane middle");
        assert!((y_value(188.0, 100.0, 93.0, -2.0, 6.0) + 2.0).abs() < 1e-9);
    }

    #[test]
    fn window_zoom_from_lane_fractions() {
        // Top quarter to the middle of [-10, 10]: [0, 5].
        assert_eq!(window_from_fractions(-10.0, 10.0, 0.25, 0.5), Some((0.0, 5.0)));
        assert_eq!(window_from_fractions(-10.0, 10.0, 0.5, 0.5), None);
        let w = Window { lo: -7.0, hi: 5.0, kind: 0 };
        assert_eq!(w.in_mode(true), (-7.0, 5.0));
        assert_eq!(w.in_mode(false), (0.0, 7.0), "now RMS: [0, max |·|]");
        for kind in [1, 2] {
            let r = Window { lo: 1.0, hi: 4.0, kind };
            assert_eq!((r.in_mode(false), r.in_mode(true)), ((1.0, 4.0), (-6.0, 6.0)), "RMS window shown instantaneous");
        }
    }

    #[test]
    fn ruler_ticks_and_labels() {
        let t = ruler_ticks(125.0, 330.0);
        let lens: Vec<f32> = t.iter().map(|t| t.len).collect();
        assert_eq!(lens, [10.0, 5.0, 7.0, 5.0, 10.0, 5.0, 7.0, 5.0, 10.0]);
        assert_eq!(t.iter().filter(|t| t.labelled).map(|t| t.x).collect::<Vec<_>>(), [125.0, 225.0, 325.0]);
        assert_eq!((tick_place(10, 4, 0.25), tick_place(10, 4, 1.6)), (26.0, 12.5));
        assert_eq!(ruler_label(TimeUnit::Milli, 0.0123, 0, 0.0), "12 мс");
        assert_eq!(ruler_label(TimeUnit::Micro, 1.2345678, 0, 0.0), "1 234 568 мкс");
        assert_eq!(ruler_label(TimeUnit::Sec, 0.0004, 0, 0.0), "0.000 с");
        assert_eq!(ruler_label(TimeUnit::Samples, 0.0, 41, 0.0), "42");
        // The grid sits on the labelled major ticks, the plot's edge left out.
        assert_eq!(grid_xs(125.0, 330.0), [225.0, 325.0]);
        assert_eq!(grid_xs(125.0, 330.0), t.iter().filter(|t| t.labelled && t.i > 0).map(|t| t.x).collect::<Vec<_>>());
        // The pitch follows the work-area scale and the stride stays 4 at every scale: the same ruler, larger.
        for (dpi, k) in [(96u32, 1.0f32), (120, 1.25), (158, 1.65), (192, 2.0)] {
            crate::dpi::set(dpi);
            let t = ruler_ticks(0.0, 1000.0);
            crate::dpi::set(96);
            let labelled: Vec<&Tick> = t.iter().filter(|t| t.labelled).collect();
            assert!(labelled.iter().all(|t| t.i % 4 == 0) && labelled.len() == t.iter().filter(|t| t.i % 4 == 0).count(), "{dpi} dpi");
            assert!((labelled[1].x - 100.0 * k).abs() < 1.0, "{dpi} dpi: {}", labelled[1].x);
            assert_eq!(t.len(), (1000.0 / (25.0 * k)) as usize + 1, "{dpi} dpi: the ticks that fit");
        }
        // The units are keys.
        assert!(ruler_label(TimeUnit::Micro, 0.001, 0, 0.0).ends_with("мкс") && ruler_label(TimeUnit::Milli, 0.5, 0, 0.0).ends_with("мс"));
    }

    #[test]
    fn absolute_time_labels() {
        // Start stamp 23:59:59.9995 → the ruler wraps the hours, rounds the
        // milliseconds half up (to 1000, printed as such) and has no unit.
        let tod = fvb_core::comtrade::time_of_day("23:59:59.9995");
        assert!((tod - 86_399.999_5).abs() < 1e-9);
        assert_eq!(ruler_label(TimeUnit::Absolute, 0.0, 0, tod), "23:59:59.1000");
        assert_eq!(ruler_label(TimeUnit::Absolute, 0.0105, 0, tod), "00:00:00.010");
        assert_eq!(fvb_core::comtrade::time_of_day("10:05"), 36_300.0);
        assert_eq!(fvb_core::comtrade::time_of_day("1:2:3.5x"), 3723.5);
        assert_eq!(time_of_day_text(3723.25), "01:02:03.250");
        // Band labels: no unit or grouping; differences in samples are counts.
        assert_eq!(mark_label(TimeUnit::Micro, 1.234567, 9, 0.0), "1234567");
        assert_eq!(mark_label(TimeUnit::Milli, -0.0025, 9, 0.0), "-2");
        assert_eq!(mark_label(TimeUnit::Samples, 0.0, 9, 0.0), "10");
        assert_eq!(diff_label(TimeUnit::Samples, 0.0, 9), "9");
        assert_eq!(diff_label(TimeUnit::Absolute, 3725.0125, 0), "01:02:05.013");
        assert_eq!(status_abs_diff(125.0125), "05.013");
        assert_eq!(round_half_up(-2.5), -2);
        assert_eq!(round_half_up(2.5), 3);
        assert_eq!(group_thousands(-1234), "-1 234");
    }
}

#[cfg(test)]
mod level_tests {
    use super::*;

    /// Inside the range y = trunc(top + h − 5 − (h − 10)·t)
    /// (46.5 → 46, not 88 − trunc(41.5)); outside it (e.g. off a zoomed
    /// window) the level line is not drawn.
    #[test]
    fn level_lines_stay_in_their_lane() {
        let at = |y: f32| Some(LevelY { draw: y, hit: Some(y) });
        assert_eq!(level_y(0.0, 100.0, 93.0, -1.0, 1.0, false), at(146.0));
        assert_eq!(level_y(2.0, 100.0, 93.0, -1.0, 1.0, false), None);
        assert_eq!(level_y(1.0, 100.0, 93.0, 1.0, 1.0, false), None, "0/0 off-screen");
        // A digital lane (h 20): drawn snapped, hit unsnapped; 0.5 snaps to 0.
        assert_eq!(level_y(0.3, 100.0, 20.0, 0.0, 1.0, true), Some(LevelY { draw: 115.0, hit: Some(112.0) }));
        assert_eq!(level_y(0.5, 100.0, 20.0, 0.0, 1.0, true).map(|l| l.draw), Some(115.0));
        assert_eq!(level_y(0.51, 100.0, 20.0, 0.0, 1.0, true).map(|l| l.draw), Some(105.0));
        assert_eq!(level_y(1.0, 100.0, 20.0, 1.0, 1.0, true), Some(LevelY { draw: 115.0, hit: None }), "constant: bottom, no hit");
        assert_eq!(level_y(1.5, 100.0, 20.0, 0.0, 1.0, true), None);
    }

    /// The display window of a digital channel, from its raw samples.
    #[test]
    fn digital_windows_from_raw_samples() {
        assert_eq!(digital_window(&[false, true, false]), (0.0, 1.0));
        assert_eq!(digital_window(&[true, true]), (1.0, 1.0));
        assert_eq!(digital_window(&[false, false]), (0.0, 0.0));
        assert_eq!(digital_window(&[true, false]), (0.0, 1.0));
        assert_eq!(digital_window(&[]), (0.0, 0.0));
    }
}

/// A vertical visor's x relative to the view's left edge: the sample is looked up among the drawn columns
/// — offsets 1..=M at `trunc(o·k)` when k = 25·f ≥ 0.5, else the decimated
/// columns 1..P−1 — and found at `leftW + xrel`. A visor outside the drawn columns goes to
/// `leftW + trunc((s − first)·k)` (on `first`: `leftW`, the plot's first
/// column; left of it, left of `leftW`; past the drawn columns, beyond the
/// plot's edge), so a line is never drawn where the status bar does not say
/// (#425).
pub fn vizir_x(s: usize, first: usize, n: usize, f: f64, left_w: f32, w: f32) -> f32 {
    let k = px_per_sample() * f;
    let rem = n as i64 - first as i64 - 1;
    let cnt = (f64::from(w - left_w) / k).ceil() as i64 + 1;
    let m = rem.min(cnt);
    let d = s as i64 - first as i64;
    let found = if k >= 0.5 {
        (1..=m).contains(&d).then(|| (d as f64 * k).trunc())
    } else {
        let p = (((n as f64 - 1.0 - first as f64) * k + 0.5).floor()).min(f64::from(w - left_w - 4.0)) as i64;
        let r = if p > 0 { m as f64 / p as f64 } else { 0.0 };
        let tail = rem <= cnt;
        (1..p.max(1))
            .find(|&c| {
                let lo = (c as f64 * r).trunc() as i64;
                let hi = ((c + 1) as f64 * r).trunc() as i64 + i64::from(c + 1 == p && tail);
                d >= lo && d < hi
            })
            .map(|c| c as f64)
    };
    match found {
        Some(x) => left_w + x as f32,
        // Outside the drawn columns the visor stays where its sample is: on `first` the plot's first column
        // (#425), left of it left of the plot, right of the drawn columns right of it (never inside the plot at
        // another place than the status bar's position).
        None if d < 0 => left_w + (d as f64 * k).floor() as f32,
        None => left_w + (d as f64 * k).trunc() as f32,
    }
}

/// One В label to draw: which visor's colour, its text, its centre x
/// (relative to the view's left edge).
#[derive(Debug, Clone, PartialEq)]
pub struct VizLabel {
    pub idx: usize,
    pub text: String,
    pub x: f32,
}

/// The В label row: shown visors left of the plot
/// clamp to leftW + 2 + 13·n, past the right edge to W − 5 − 13·n (n per
/// side, in order В1 В2 В3 — the step is sideways); unclamped labels on the
/// plot closer than half their widths merge with one space — «В1 В2 [В3]»,
/// else «В1 В3 [В2]», else «В2 В3» — keeping the first member's colour and
/// x; clamped labels never merge. `xs` = (shown, x); `width` measures a text.
pub fn vizir_labels(xs: [(bool, f32); 3], left_w: f32, w: f32, width: &dyn Fn(&str) -> f32) -> Vec<VizLabel> {
    let mut x: Vec<f32> = xs.iter().map(|v| v.1).collect();
    let mut clamped = [false; 3];
    let mut n = 0.0;
    for i in 0..3 {
        if xs[i].0 && x[i] <= left_w {
            x[i] = left_w + 2.0 + crate::dpi::s(13.0) * n;
            clamped[i] = true;
            n += 1.0;
        }
    }
    n = 0.0;
    for i in 0..3 {
        if xs[i].0 && !clamped[i] && x[i] >= w {
            x[i] = w - 5.0 - crate::dpi::s(13.0) * n;
            clamped[i] = true;
            n += 1.0;
        }
    }
    let mut cand: Vec<bool> = (0..3).map(|i| xs[i].0 && x[i] > left_w && !clamped[i]).collect();
    let names: Vec<String> = ["visor-v1", "visor-v2", "visor-v3"].iter().map(|k| crate::i18n::tr(k)).collect();
    let mut text = names.clone();
    let mut wd: Vec<f32> = text.iter().map(|t| width(t)).collect();
    let close = |a: usize, b: usize, wd: &[f32], x: &[f32]| (x[a] - x[b]).abs() < (wd[a] / 2.0).trunc() + (wd[b] / 2.0).trunc();
    let mut absorbed = false;
    if cand[0] && cand[1] && close(0, 1, &wd, &x) {
        text[0] = format!("{} {}", text[0], text[1]);
        wd[0] = width(&text[0]);
        cand[1] = false;
        absorbed = true;
        if cand[2] && close(0, 2, &wd, &x) {
            text[0] = format!("{} {}", text[0], names[2]);
            cand[2] = false;
        }
    } else if cand[0] && cand[2] && close(0, 2, &wd, &x) {
        text[0] = format!("{} {}", text[0], names[2]);
        wd[0] = width(&text[0]);
        cand[2] = false;
        absorbed = true;
        if cand[1] && close(0, 1, &wd, &x) {
            text[0] = format!("{} {}", text[0], names[1]);
            cand[1] = false;
        }
    }
    if !absorbed && cand[1] && cand[2] && close(1, 2, &wd, &x) {
        text[1] = format!("{} {}", text[1], names[2]);
        cand[2] = false;
    }
    (0..3).filter(|&i| cand[i] || clamped[i]).map(|i| VizLabel { idx: i, text: text[i].clone(), x: x[i] }).collect()
}

#[cfg(test)]
mod vizir_tests {
    use super::*;

    #[test]
    fn vizir_x_is_the_drawn_column_with_the_fallback_quirk() {
        // 25 px per sample (f = 1), first 10, leftW 150, W 1000.
        assert_eq!(vizir_x(14, 10, 480, 1.0, 150.0, 1000.0), 150.0 + 100.0);
        // On `first` itself: not searched — the plot's first column (drawn, not at 0).
        assert_eq!(vizir_x(10, 10, 480, 1.0, 150.0, 1000.0), 150.0);
        // Past the right edge: at its own place beyond it, not inside the plot (#425).
        let beyond = 10 + 36;
        let x = vizir_x(beyond, 10, 480, 1.0, 150.0, 1000.0);
        assert_eq!(x, 150.0 + 36.0 * 25.0);
        assert!(x > 1000.0);
        // Left of the first sample: left of the plot.
        assert!(vizir_x(7, 10, 480, 1.0, 150.0, 1000.0) < 150.0);
        assert!(vizir_x(9, 10, 480, 0.02, 150.0, 1000.0) < 150.0, "also at several samples a pixel");
        // Truncation, not rounding (k = 12.5).
        assert_eq!(vizir_x(11, 10, 480, 0.5, 150.0, 1000.0), 150.0 + 12.0);
    }

    #[test]
    fn labels_clamp_sideways_and_merge_with_a_space() {
        let w = |t: &str| 8.0 * t.chars().count() as f32;
        // В1 left of the plot, В2 and В3 past the right edge.
        let l = vizir_labels([(true, 50.0), (true, 1200.0), (true, 1100.0)], 150.0, 1000.0, &w);
        assert_eq!(l.iter().map(|v| (v.idx, v.x)).collect::<Vec<_>>(), vec![(0, 152.0), (1, 995.0), (2, 982.0)]);
        // Close labels merge: «В1 В2 В3» in В1's colour at В1's x.
        let l = vizir_labels([(true, 500.0), (true, 505.0), (true, 510.0)], 150.0, 1000.0, &w);
        assert_eq!(l, vec![VizLabel { idx: 0, text: "В1 В2 В3".into(), x: 500.0 }]);
        // В1 with В3 first, then В2 within the widened label: «В1 В3 В2».
        let l = vizir_labels([(true, 500.0), (true, 525.0), (true, 504.0)], 150.0, 1000.0, &w);
        assert_eq!(l[0].text, "В1 В3 В2");
        // В1 apart: «В2 В3» in В2's colour.
        let l = vizir_labels([(true, 300.0), (true, 600.0), (true, 604.0)], 150.0, 1000.0, &w);
        assert_eq!(l.iter().map(|v| v.text.as_str()).collect::<Vec<_>>(), ["В1", "В2 В3"]);
        // Hidden visors take no part.
        assert!(vizir_labels([(false, 500.0), (false, 0.0), (false, 0.0)], 150.0, 1000.0, &w).is_empty());
    }

    /// The step between clamped badges follows the chrome scale (13 px at 100 %).
    #[test]
    fn the_clamped_badge_step_scales_with_the_chrome() {
        let w = |t: &str| 8.0 * t.chars().count() as f32;
        crate::dpi::set(158);
        let step = crate::dpi::s(13.0);
        let left = vizir_labels([(true, 50.0), (true, 60.0), (false, 0.0)], 150.0, 1000.0, &w);
        let right = vizir_labels([(false, 0.0), (true, 1200.0), (true, 1100.0)], 150.0, 1000.0, &w);
        crate::dpi::set(96);
        assert!(step > 20.0);
        assert_eq!(left[1].x - left[0].x, step, "left clamp");
        assert_eq!(right[0].x - right[1].x, step, "right clamp");
    }
}

/// Where on the axis the samples of a channel stand that were taken `skew` seconds after their rows (#467): the first sample and the
/// place of each from it on, in samples of the record, at the time `times[k] + skew` between the rows around it. So they never
/// run back, whatever the rates are. They are the samples `first..=last` and those that the skew brings into view beside them.
/// None while each of them is less than `half` samples from its row.
///
/// Before the first row and past the last one the axis goes on at the step there. Where the times in view do not ascend (a
/// damaged stamp) every sample is as many of the usual `step` away.
pub fn skewed_places(times: &[f64], step: f64, skew: f64, (first, last): (usize, usize), half: f64) -> Option<(usize, Vec<f64>)> {
    let n = times.len();
    if skew == 0.0 || n < 2 || last < first || last >= n || !may_be_far(times, skew.abs(), (first, last), half) {
        return None;
    }
    let (mut from, mut to) = (first, last);
    while from > 0 && times[from] + skew > times[first] {
        from -= 1;
    }
    while to + 1 < n && times[to] + skew < times[last] {
        to += 1;
    }
    let (from, places) = if times[from..=(to + 1).min(n - 1)].is_sorted() {
        let step_at = |j: usize| Some(times[j + 1] - times[j]).filter(|s| *s > 0.0).unwrap_or(step);
        let mut j = from.min(n - 2);
        while j > 0 && times[j] > times[from] + skew {
            j -= 1;
        }
        let place = |k: usize| {
            let u = times[k] + skew;
            while j + 2 < n && times[j + 1] <= u {
                j += 1;
            }
            let part = (u - times[j]) / step_at(j);
            // (Only at the ends of the record may it be outside the step.)
            j as f64 + if j == 0 || j == n - 2 { part } else { part.clamp(0.0, 1.0) }
        };
        (from, (from..=to).map(place).collect::<Vec<_>>())
    } else {
        let by = skew / step;
        let more = |x: f64| x.clamp(0.0, n as f64).ceil() as usize;
        let from = first.saturating_sub(more(by));
        (from, (from..=(last + more(-by)).min(n - 1)).map(|k| k as f64 + by).collect())
    };
    let far = places.iter().enumerate().any(|(i, p)| (p - (from + i) as f64).abs() >= half);
    (far && places.iter().all(|p| p.is_finite())).then_some((from, places))
}

/// Whether a sample of `first..=last` may be `half` samples from its row or more by a skew of `skew` seconds: a few of the times tell
/// that it is not, so that a long record in view costs nothing. (So many steps within the skew hold half as many between two of
/// the places looked at, or the steps past the record's end do.)
fn may_be_far(times: &[f64], skew: f64, (first, last): (usize, usize), half: f64) -> bool {
    let (n, many) = (times.len(), half.min(times.len() as f64) as usize);
    if many < 4 {
        return true;
    }
    let (stride, width) = (many / 4, many / 4);
    let within = |j: usize| times[(j + width).min(n - 1)] - times[j] <= skew;
    let ends = [times[1] - times[0], times[n - 1] - times[n - 2]];
    (first.saturating_sub(many + stride)..=last + stride).step_by(stride).filter(|j| j + width < n).any(within) || within(0) || within(n - 1 - width) || ends.iter().any(|s| skew >= s * width as f64)
}

/// The last sample the analog painter draws:
/// offsets 0..min(⌈W/(k·ratio)⌉, len − first) from `first`, W the plot
/// width, k = 25·f, `ratio` the lane's [`lane_ratio`].
pub fn drawn_last(len: usize, first: usize, f: f64, plot_w: f32, ratio: f64) -> Option<usize> {
    let k = px_per_sample() * f * ratio;
    let count = ((f64::from(plot_w.max(0.0)) / k).ceil() as usize).min(len.saturating_sub(first));
    (count > 0).then(|| first + count - 1)
}

/// The painters' scale of a channel with an own rate: the record's integer rate ÷ the channel's own
/// rate, 1 when it has none. After «Об’єднати» and a rate change in
/// «Параметри файлу…» (which sets only the record's) it is not 1: the analog
/// painters visit ⌈W/(25f·ratio)⌉ samples — a lane of a record whose rate
/// was raised stops short of the right edge — and a digital lane's base bar
/// is ratio times as long.
pub fn lane_ratio(rec_rate: f64, own_rate: f64) -> f64 {
    if own_rate == 0.0 {
        1.0
    } else {
        rec_rate / own_rate
    }
}

/// GDI draws a pen on whole pixels; egui centres a stroke on its
/// coordinate, so a 1 px line at a whole coordinate smears over two pixels
/// at half strength. These snap axis-aligned strokes to pixel centres (an
/// even width to the pixel edge), in physical pixels.
pub trait PixelLines {
    fn px_hline(&self, x: impl Into<eframe::egui::Rangef>, y: f32, s: eframe::egui::Stroke);
    fn px_vline(&self, x: f32, y: impl Into<eframe::egui::Rangef>, s: eframe::egui::Stroke);
    /// A horizontal or vertical segment snapped; any other as it is.
    fn px_segment(&self, pts: [eframe::egui::Pos2; 2], s: eframe::egui::Stroke);
    fn px_rect_stroke(&self, r: eframe::egui::Rect, s: eframe::egui::Stroke);
}

pub(crate) fn px_snap(ppp: f32, v: f32, w: f32) -> f32 {
    if (w * ppp).round() as i64 % 2 == 1 {
        ((v * ppp).floor() + 0.5) / ppp
    } else {
        (v * ppp).round() / ppp
    }
}

impl PixelLines for eframe::egui::Painter {
    fn px_hline(&self, x: impl Into<eframe::egui::Rangef>, y: f32, s: eframe::egui::Stroke) {
        self.hline(x, px_snap(self.ctx().pixels_per_point(), y, s.width), s);
    }
    fn px_vline(&self, x: f32, y: impl Into<eframe::egui::Rangef>, s: eframe::egui::Stroke) {
        self.vline(px_snap(self.ctx().pixels_per_point(), x, s.width), y, s);
    }
    fn px_segment(&self, [a, b]: [eframe::egui::Pos2; 2], s: eframe::egui::Stroke) {
        let ppp = self.ctx().pixels_per_point();
        if a.y == b.y {
            let y = px_snap(ppp, a.y, s.width);
            self.line_segment([eframe::egui::pos2(a.x, y), eframe::egui::pos2(b.x, y)], s);
        } else if a.x == b.x {
            let x = px_snap(ppp, a.x, s.width);
            self.line_segment([eframe::egui::pos2(x, a.y), eframe::egui::pos2(x, b.y)], s);
        } else {
            self.line_segment([a, b], s);
        }
    }
    fn px_rect_stroke(&self, r: eframe::egui::Rect, s: eframe::egui::Stroke) {
        let ppp = self.ctx().pixels_per_point();
        let q = |v: f32| px_snap(ppp, v, s.width);
        let r = eframe::egui::Rect::from_min_max(eframe::egui::pos2(q(r.left()), q(r.top())), eframe::egui::pos2(q(r.right()), q(r.bottom())));
        // Square: four lines — a stroked rect straddles its outline and
        // comes out over two pixels — on GDI's Rectangle pixels: the left
        // and top edges in, the right and bottom ones out (a 16 px box is
        // 16 pixels).
        let (rt, bt) = (r.right() - 1.0 / ppp, r.bottom() - 1.0 / ppp);
        let h = s.width / 2.0;
        self.hline(r.left() - h..=rt + h, r.top(), s);
        self.hline(r.left() - h..=rt + h, bt, s);
        self.vline(r.left(), r.top()..=bt, s);
        self.vline(rt, r.top()..=bt, s);
    }
}

/// An aliased polyline as GDI draws it (the analog painters' Polyline): the vertices on whole pixels, each
/// segment's pixels by rounding
/// along its major axis with the end pixel left out (the next segment
/// starts there), merged into vertical runs — one rectangle per run,
/// `[x, x + 1) × [y0, y1 + 1)`. Steps are taken per column, so a long record
/// costs one or two runs per vertex.
///
/// `w` is the pen: a square of `w` whole pixels (`dpi::zs(1)`, display scaling of the channel area, design §2) that
/// widens every run to `[x, x + w) × [y0, y1 + w)`, moved by `−⌊(w − 1) / 2⌋` on both axes so the pen is centred on
/// the pixel the 1 px line covered. The same mesh of rectangles at every width (the runs of neighbouring columns
/// overlap), so the cost does not grow with it; `w = 1` is today's line.
#[cfg(test)]
pub fn aliased_runs(pts: &[eframe::egui::Pos2], w: f32) -> Vec<eframe::egui::Rect> {
    aliased_runs_at(pts, w, 1.0)
}

/// The runs a [`RunPen`] of `w` points draws through `pts` on a screen of `ppp` device pixels a point; `ppp == 1` is
/// [`aliased_runs`] itself.
#[cfg(test)]
pub fn aliased_runs_at(pts: &[eframe::egui::Pos2], w: f32, ppp: f32) -> Vec<eframe::egui::Rect> {
    let mut runs = Vec::new();
    let mut pen = RunPen::new(w, ppp);
    let mut out = |r| runs.push(r);
    pts.iter().for_each(|&p| pen.line_to(p, &mut out));
    pen.lift(&mut out);
    runs
}

/// The farthest row a segment of a [`RunPen`] is worked out with, either way: the difference of two such rows still
/// fits `i64`. A finite sample of 1e30 on a zoomed channel gives rows past it (#526).
const PEN_ROW_MAX: i64 = 1 << 61;
/// The farthest row a run goes out with, either way: far beyond any view, and no more than a segment the pen could
/// always draw gives the renderers.
const PEN_RUN_MAX: i64 = 1 << 31;

/// The rows of a segment with an end past [`PEN_ROW_MAX`]: both times one factor, so the line crosses the view's
/// columns where it did; neither brought nearer than [`PEN_RUN_MAX`] rows (or than it is), far off any view.
#[cold]
fn pulled_in(a: f32, b: f32) -> (i64, i64) {
    let [a, b] = [a, b].map(|v| f64::from(v.clamp(f32::MIN, f32::MAX)));
    let k = PEN_ROW_MAX as f64 / a.abs().max(b.abs());
    let row = |v: f64| (v.abs() * k).max(v.abs().min(PEN_RUN_MAX as f64)).copysign(v) as i64;
    (row(a), row(b))
}

/// The pen of the aliased polyline (`aliased_runs` has its rules), moved from vertex to vertex: each run goes out as
/// soon as it is whole, so a curve of any length needs no list of its points. On a screen of `ppp` device pixels a point
/// (egui's fractional scale off Windows, #383) the vertices are on whole device pixels, the runs one device pixel wide
/// and the pen `w` points rounded to whole device pixels, all given back in points: every edge on a device pixel's edge,
/// as crisp as at one pixel a point.
pub struct RunPen {
    ppp: f32,
    /// The pen in device pixels, and how far it starts before the 1 px line's pixel.
    w: f32,
    off: f32,
    /// The last vertex and the open run (its column, its first and last row), in device pixels.
    last: Option<(i64, i64)>,
    /// The last vertex's row before it was cut to `i64`.
    row: f32,
    run: Option<(i64, i64, i64)>,
}

impl RunPen {
    pub fn new(w: f32, ppp: f32) -> RunPen {
        let w = (w * ppp).round().max(1.0);
        RunPen { ppp, w, off: ((w - 1.0) / 2.0).floor(), last: None, row: 0.0, run: None }
    }

    /// Draws the segment from the last vertex to `p`, its end pixel left out; after [`RunPen::lift`] (or at first) only
    /// goes to `p`.
    #[inline]
    pub fn line_to(&mut self, p: eframe::egui::Pos2, out: &mut impl FnMut(eframe::egui::Rect)) {
        let row = (p.y * self.ppp).round();
        let prev = std::mem::replace(&mut self.row, row);
        let mut to = ((p.x * self.ppp).round() as i64, row as i64);
        let Some(mut from) = self.last.replace(to) else { return };
        if from.1.unsigned_abs().max(to.1.unsigned_abs()) > PEN_ROW_MAX as u64 {
            (from.1, to.1) = pulled_in(prev, row);
        }
        if from.0 != to.0 {
            self.segment(from, to, out);
        } else if from.1 != to.1 {
            // Within one column (most segments of a long record): what `segment` comes to there, without its divisions.
            self.span(from.0, from.1, to.1 - (to.1 - from.1).signum(), out);
        }
    }

    /// Ends the line: the next vertex begins another.
    pub fn lift(&mut self, out: &mut impl FnMut(eframe::egui::Rect)) {
        self.last = None;
        self.end_run(out);
    }

    /// The pixels of one segment between columns: rounded along its major axis.
    fn segment(&mut self, (x0, y0): (i64, i64), (x1, y1): (i64, i64), out: &mut impl FnMut(eframe::egui::Rect)) {
        // Round half up: ⌊(2a + b) / 2b⌋, b > 0.
        let rhu = |a: i64, b: i64| (2 * a + b).div_euclid(2 * b);
        let (dx, dy) = (x1 - x0, y1 - y0);
        let (adx, n) = (dx.abs(), dx.abs().max(dy.abs()));
        if dy.abs() > adx {
            // Y-major: in each column a contiguous range of steps, a step a row (`n` is |dy|). The ceiling of
            // `m · n / 2adx` is a step, at most `n`; the product before it can pass `i64` (#526).
            let ceil = |m: i64| (i128::from(m) * i128::from(n) + i128::from(2 * adx - 1)).div_euclid(i128::from(2 * adx)) as i64;
            for k in 0..=adx {
                let lo = if k == 0 { 0 } else { ceil(2 * k - 1) };
                let hi = if k == adx { n - 1 } else { ceil(2 * k + 1) - 1 };
                if lo <= hi {
                    self.span(x0 + dx.signum() * k, y0 + dy.signum() * lo, y0 + dy.signum() * hi, out);
                }
            }
        } else {
            // X-major: |dy| and the steps are at most the columns apart.
            let y_at = |s: i64| y0 + dy.signum() * rhu(dy.abs() * s, n);
            for s in 0..n {
                self.span(x0 + dx.signum() * s, y_at(s), y_at(s), out);
            }
        }
    }

    /// The rows from `a` to `b` of column `x`: they join the open run when they touch it.
    #[inline]
    fn span(&mut self, x: i64, a: i64, b: i64, out: &mut impl FnMut(eframe::egui::Rect)) {
        let (a, b) = (a.min(b), a.max(b));
        match &mut self.run {
            Some((cx, lo, hi)) if *cx == x && a <= *hi + 1 && b >= *lo - 1 => {
                *lo = (*lo).min(a);
                *hi = (*hi).max(b);
            }
            _ => {
                self.end_run(out);
                self.run = Some((x, a, b));
            }
        }
    }

    /// The open run as the pen draws it: `[x, x + 1) × [lo, hi + 1)` grown to the pen's square and moved to centre it.
    fn end_run(&mut self, out: &mut impl FnMut(eframe::egui::Rect)) {
        use eframe::egui::{pos2, Rect};
        if let Some((x, lo, hi)) = self.run.take() {
            let (off, grow) = (self.off, self.w - 1.0);
            let (lo, hi) = (lo.clamp(-PEN_RUN_MAX, PEN_RUN_MAX), hi.clamp(-PEN_RUN_MAX, PEN_RUN_MAX));
            let r = Rect::from_min_max(pos2(x as f32 - off, lo as f32 - off), pos2(x as f32 + 1.0 - off + grow, hi as f32 + 1.0 - off + grow));
            out(Rect::from_min_max(r.min / self.ppp, r.max / self.ppp));
        }
    }
}

/// What the digital painter draws, x relative to leftW: the
/// filled runs (left, right) and, zoomed out, the transition ticks.
#[derive(Debug, Default, PartialEq)]
pub struct DigitalShapes {
    pub runs: Vec<(f32, f32)>,
    pub ticks: Vec<f32>,
}

/// The pixel sizes the digital painters add to their runs, whole device pixels at the channel area's scale: `w` the
/// pen (the one pixel a run reaches past the transition sample, a tick's width: `dpi::zs(1)`), `tail` the stub of a
/// run that reaches the data end (`dpi::zs(4)`). `UNIT` is 1 and 4, the sizes at 100 %.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DigitalPx {
    pub w: f32,
    pub tail: f32,
}

impl DigitalPx {
    #[cfg(test)]
    pub const UNIT: DigitalPx = DigitalPx { w: 1.0, tail: 4.0 };

    /// The sizes at the current display and channel-area scale.
    pub fn now() -> Self {
        DigitalPx { w: crate::dpi::zline(1.0), tail: crate::dpi::zs(4.0) }
    }

    /// A tick of width `w` centred on its column `x` (the pen's offset of `aliased_runs`), counted in device pixels
    /// ([`crate::dpi::device`]: a pen under a point wide off Windows is one device pixel, not moved).
    pub fn tick_left(&self, x: f32) -> f32 {
        let d = crate::dpi::device();
        x - ((self.w * d - 1.0) / 2.0).floor().max(0.0) / d
    }
}

/// `on(i)` is sample i's state (false past the end). k = 25·f ≥ 0.5: one
/// rectangle per run at truncated x, a run ending at an off sample reaching
/// trunc(i·k) + `px.w` (1), one at the data end + `px.tail` (4); k < 0.5:
/// columns j = 1..P−1 (P = min(rhu(M·k), W − 4), r = count / P) OR-ed into
/// runs, a red tick where a column mixes on and off. A run that only starts
/// at the last visible offset is not drawn.
pub fn digital_shapes(on: &dyn Fn(usize) -> bool, len: usize, first: usize, f: f64, plot_w: f32, px: DigitalPx) -> DigitalShapes {
    let mut out = DigitalShapes::default();
    if len == 0 || first >= len {
        return out;
    }
    let k = px_per_sample() * f;
    let m = len as i64 - first as i64 - 1;
    let n0 = (f64::from(plot_w) / k).ceil() as i64 + 1;
    let count = n0.min(m).max(0);
    let tx = |i: i64| (i as f64 * k).trunc() as f32;
    if k >= 0.5 {
        let (mut state, mut start) = (on(first), 0i64);
        for i in 1..=count {
            let idx = first + i as usize;
            let at_end = idx + 1 >= len;
            let v = on(idx);
            if !state && v {
                start = i;
                if at_end {
                    out.runs.push((tx(i), tx(i) + px.tail));
                }
            } else if state && (!v || i == count) {
                out.runs.push((tx(start), tx(i) + if at_end { px.tail } else { px.w }));
            }
            state = v;
        }
        return out;
    }
    let p = ((m as f64 * k + 0.5).floor() as i64).min((plot_w - 4.0) as i64);
    if p <= 1 {
        return out;
    }
    let r = count as f64 / p as f64;
    let tail = m <= n0;
    let column = |j: i64, extend: bool| {
        let lo = (j as f64 * r).trunc() as i64;
        let hi = ((j + 1) as f64 * r).trunc() as i64 + i64::from(extend && j == p - 1 && tail);
        let (mut any, mut all) = (false, true);
        for o in lo.max(0)..hi {
            let idx = first + o as usize;
            if idx >= len {
                continue;
            }
            let v = on(idx);
            any |= v;
            all &= v;
        }
        (any, all)
    };
    let (mut state, mut start) = (on(first), 0i64);
    for j in 1..p {
        let flag = j == p - 1 && tail;
        let (any, _) = column(j, true);
        if !state && any {
            start = j;
            if flag {
                out.runs.push((j as f32, j as f32 + px.tail));
            }
        } else if state && (!any || j == p - 1) {
            out.runs.push((start as f32, j as f32 + if flag { px.tail } else { 0.0 }));
        }
        state = any;
    }
    for j in 1..p {
        let (any, all) = column(j, false);
        if any && !all {
            out.ticks.push(j as f32);
        }
    }
    out
}

/// Time of record sample `i` in µs from a times array in seconds:
/// past the end the last time plus ⌊(i − len + 1)·10⁶/rate⌉
/// (half up).
pub fn time_us(t: &[f64], rate: f64, i: usize) -> f64 {
    extrapolated_us(t, i, |n| round_half_up(n * 1e6 / rate) as f64)
}

/// A channel's own sample time (a channel with own times): the same, but
/// the step past the end, (i − len + 1)·10⁶/rate, is not rounded.
pub fn own_time_us(t: &[f64], rate: f64, i: usize) -> f64 {
    extrapolated_us(t, i, |n| n * 1e6 / rate)
}

fn extrapolated_us(t: &[f64], i: usize, step: impl Fn(f64) -> f64) -> f64 {
    let t0 = t.first().copied().unwrap_or(0.0);
    match t.get(i) {
        Some(&v) => ((v - t0) * 1e6).round(),
        None => {
            let last = t.last().map_or(0.0, |&v| ((v - t0) * 1e6).round());
            // The index is a 32-bit unsigned count (−1 wraps).
            let n = (i as u32).wrapping_sub(t.len() as u32).wrapping_add(1);
            last + step(f64::from(n))
        }
    }
}

/// How far past a pasted channel's samples (and past the record's) a readout or a drawn point follows its times.
/// Far enough that every window of a real channel reads 0 there; without it a damaged rate gives an index of
/// billions, which does not fit into memory, or one past 32 bits, which is never reached (#527).
const PASTED_REACH: usize = 1 << 20;

/// A pasted, not yet merged (bit 14) channel against the record: its own
/// times and rate, the record's, and the merge offset.
#[derive(Clone, Copy)]
pub struct PastedTimes<'a> {
    pub own: &'a [f64],
    pub own_rate: f64,
    pub rec: &'a [f64],
    pub rec_rate: f64,
    pub offset: f64,
}

impl PastedTimes<'_> {
    /// The channel's own time (the record's rate when its own
    /// is 0); the record's time without own times.
    fn ct(&self, i: usize) -> f64 {
        if self.own.is_empty() {
            return time_us(self.rec, self.rec_rate, i);
        }
        let rate = if self.own_rate == 0.0 { self.rec_rate } else { self.own_rate };
        own_time_us(self.own, rate, i)
    }

    /// The own samples around record sample `k` as the stats panel scans
    /// them: t = T(k) − offset·10⁶; i = the first own
    /// index **from 1** with ct(i) ≥ t (past the values the times run on at
    /// the own rate), j = i − 1, and frac = (t − ct(j)) / (ct(i) − ct(j)) —
    /// negative before the paste, so the line through samples 0 and 1
    /// extends backwards.
    pub fn bracket(&self, k: usize, n: usize) -> (usize, usize, f64) {
        self.scan(k, n, 1)
    }

    /// The scan from own index `from`; with `from` = 0 and the first own
    /// time already ≥ t, j = i − 1 wraps (a 32-bit count): v(j) reads 0 and
    /// ct(j) lies 2³² − len own periods on, so frac ≈ 1.
    fn scan(&self, k: usize, n: usize, from: usize) -> (usize, usize, f64) {
        let t = time_us(self.rec, self.rec_rate, k) - self.offset * 1e6;
        let last = n.max(from + 1) - 1;
        let mut i = if t <= self.ct(last) {
            (from..=last).find(|&i| self.ct(i) >= t).unwrap_or(last)
        } else {
            // Past the values: jump by the own period, then settle.
            let rate = if self.own_rate == 0.0 { self.rec_rate } else { self.own_rate };
            let step = 1e6 / rate;
            let past = ((t - self.ct(last)) / step).floor();
            // Out of reach (a damaged rate, a negative one too): two indices past the values, where all reads 0.
            if !(0.0..=PASTED_REACH as f64).contains(&past) {
                return (last + PASTED_REACH, last + PASTED_REACH + 1, 0.0);
            }
            last + past as usize
        };
        while i > from && self.ct(i - 1) >= t {
            i -= 1;
        }
        while self.ct(i) < t {
            i += 1;
        }
        let j = if i == 0 { u32::MAX as usize } else { i - 1 };
        let (cj, ci) = (self.ct(j), self.ct(i));
        (j, i, (t - cj) / (ci - cj))
    }

    /// The vector diagram's phasor of a pasted channel at record sample `k`:
    /// its own phasor cache scanned by own time **from index
    /// 0**, v(j) + (v(i) − v(j))·frac, an entry past the cache or with a NaN
    /// part reading 0.
    pub fn phasor_at(&self, k: usize, cache: &[num_complex::Complex64]) -> num_complex::Complex64 {
        let v = |m: usize| cache.get(m).copied().filter(|z| !z.re.is_nan() && !z.im.is_nan()).unwrap_or_default();
        let (j, i, frac) = self.scan(k, cache.len(), 0);
        v(j) + (v(i) - v(j)) * frac
    }

    /// Whether [`PastedTimes::phasor_at`] reads one of `n` own phasors that is none (`gaps`).
    pub fn phasor_lacks(&self, k: usize, n: usize, gaps: &fvb_core::gaps::Gaps) -> bool {
        let none = |m: usize| m < n && gaps.at(m);
        !gaps.is_empty() && {
            let (j, i, frac) = self.scan(k, n, 0);
            frac != 1.0 && none(j) || frac != 0.0 && none(i)
        }
    }

    /// The value at record sample `k` the stats panel reads out:
    /// v(j) + (v(i) − v(j))·frac over [`Self::bracket`], a sample past the
    /// values reading 0 — so past the last one it falls to 0 within one own
    /// period, then stays 0.
    pub fn value_at(&self, k: usize, n: usize, v: &dyn Fn(usize) -> f64) -> f64 {
        if n == 0 {
            return 0.0;
        }
        let (j, i, frac) = self.bracket(k, n);
        let val = |m: usize| if m < n { v(m) } else { 0.0 };
        val(j) + (val(i) - val(j)) * frac
    }

    /// A per-index statistic (RMS, A1) of a pasted channel at record sample `k`: R(j) + (R(j) − R(i))·frac — the
    /// interpolation mirrored (a quirk kept on purpose: the statistics readouts of a pasted channel use it).
    pub fn stat_at(&self, k: usize, n: usize, r: &dyn Fn(usize) -> f64) -> f64 {
        if n == 0 {
            return 0.0;
        }
        let (j, i, frac) = self.bracket(k, n);
        let rj = r(j);
        rj + (rj - r(i)) * frac
    }

    /// The window of a pasted channel's own statistics:
    /// [`fvb_core::signal::own_period`] at the record's network frequency, or `rec_n` without
    /// an own rate.
    pub fn own_period(&self, rec_n: usize, line_freq: f64) -> usize {
        if self.own_rate == 0.0 {
            rec_n
        } else {
            fvb_core::signal::own_period(self.own_rate, line_freq).max(1)
        }
    }

    /// R/r: 1 when the channel has no rate.
    pub fn ratio(&self) -> f64 {
        if self.own_rate == 0.0 {
            1.0
        } else {
            self.rec_rate / self.own_rate
        }
    }

    /// The first drawn sample: d = offset − (T(s) − T(0)); when
    /// d < 0 the first one whose own time reaches −d, else 0; `n` (the channel's count) when none of its samples
    /// does: past them a damaged rate's steps are next to nothing, and the search would not end (#527).
    pub fn first(&self, s: usize, n: usize) -> usize {
        let d = self.offset * 1e6 - time_us(self.rec, self.rec_rate, s);
        if d >= 0.0 {
            return 0;
        }
        (0..n).find(|&i| self.ct(i) >= -d).unwrap_or(n)
    }

    /// The x offsets from the plot left of samples `from..to`:
    /// x_t = own time + offset; a forward scan
    /// keeps T(j) ≤ x_t ≤ T(j+1) (skipped while x_t < T(j));
    /// ((x_t − T(j)) / (T(j+1) − T(j)) + j − s)·25f rounded half up.
    pub fn xs(&self, from: usize, to: usize, s: usize, f: f64) -> Vec<f32> {
        let pps = px_per_sample();
        self.places(from, to).into_iter().map(|p| round_half_up((p - s as f64) * pps * f) as f32).collect()
    }

    /// The same places in the record's samples, not rounded.
    pub fn places(&self, from: usize, to: usize) -> Vec<f64> {
        let t = |j: usize| time_us(self.rec, self.rec_rate, j);
        let (mut j, mut tj, mut tj1) = (0usize, t(0), t(1));
        // A time past this many record samples is placed along the last interval reached.
        let reach = self.rec.len() + PASTED_REACH;
        (from..to)
            .map(|i| {
                let x = self.ct(i) + self.offset * 1e6;
                if x >= tj {
                    while tj1 < x && j < reach {
                        j += 1;
                        (tj, tj1) = (tj1, t(j + 1));
                    }
                }
                (x - tj) / (tj1 - tj) + j as f64
            })
            .collect()
    }

    /// Samples visited by the analog painter: k..min(N, ⌈W/(25f·R/r)⌉ + k).
    pub fn analog_end(&self, n: usize, k: usize, f: f64, plot_w: f32) -> usize {
        let c = ((f64::from(plot_w) / (px_per_sample() * f * self.ratio())).ceil() as usize).saturating_add(k);
        c.min(n)
    }

    /// Samples visited by the digital painter: count = min(⌈W/(25f·R/r)⌉ +
    /// 5, N − s) — the record index taken from the channel's count, an
    /// unsigned compare (N < s: no clamp) — then k..k + ⌊11·count/10⌋, at most
    /// 2N + 16: past the channel's samples everything is off, and a damaged
    /// rate's count would not fit into memory (#527).
    pub fn digital_end(&self, n: usize, s: usize, k: usize, f: f64, plot_w: f32) -> usize {
        let c = ((f64::from(plot_w) / (px_per_sample() * f * self.ratio())).ceil() as usize).saturating_add(5);
        let c = match n.checked_sub(s) {
            Some(m) => c.min(m),
            None => c,
        };
        k.saturating_add(c.saturating_mul(11) / 10).min(2 * n + 16)
    }
}

/// A pasted digital lane's rectangles, x offsets
/// from the plot left: a run opens at an on sample (a lone last sample
/// gives x..x+`tail`, 4); it closes at the next off sample, or at the last
/// visited one, reaching that sample's x (+4 at the channel's last
/// sample, +`tail`). Past the values a sample is off; NaN is on.
pub fn pasted_digital_runs(on: &dyn Fn(usize) -> bool, n: usize, from: usize, xs: &[f32], tail: f32) -> Vec<(f32, f32)> {
    let mut out = Vec::new();
    let (mut open, mut start) = (false, 0.0f32);
    let end = from + xs.len();
    for (o, &x) in xs.iter().enumerate() {
        let i = from + o;
        let v = on(i);
        let last = i + 1 >= n;
        if !open {
            if v {
                open = true;
                start = x;
                if last {
                    out.push((x, x + tail));
                }
            }
        } else if !v || i + 1 == end {
            out.push((start, x + if last { tail } else { 0.0 }));
            open = v;
        }
    }
    out
}

#[cfg(test)]
mod draw_tests {
    use super::*;
    use eframe::egui::{Pos2, Rect};

    #[test]
    fn pasted_value_at_the_cursor() {
        // Record every 0.5 ms; a paste of 1, 2, 3, 4, 5 at 1 kHz from 1 ms.
        let rec: Vec<f64> = (0..20).map(|i| f64::from(i) / 2000.0).collect();
        let own: Vec<f64> = (0..5).map(|i| f64::from(i) / 1000.0).collect();
        let vals = [1.0, 2.0, 3.0, 4.0, 5.0];
        let p = PastedTimes { own: &own, own_rate: 1000.0, rec: &rec, rec_rate: 2000.0, offset: 0.001 };
        let at = |k: usize| p.value_at(k, 5, &|m| vals[m]);
        assert_eq!(at(2), 1.0, "on the first sample");
        assert_eq!(at(4), 2.0);
        assert_eq!(at(5), 2.5, "linear between own samples");
        // Before the paste: the line through own samples 0 and 1 extended
        // backwards (the scan starts at own index 1).
        assert_eq!((at(0), at(1)), (0.0, 0.5));
        // RMS / A1: R(j) + (R(j) − R(i))·frac, the mirrored interpolation.
        let r = |m: usize| [10.0, 20.0, 30.0, 40.0, 50.0][m.min(4)];
        // k = 5: t = 1500 µs between own samples 1 and 2.
        assert_eq!(p.stat_at(5, 5, &r), 20.0 + (20.0 - 30.0) * 0.5);
        assert_eq!([50.0, 60.0, 0.0].map(|f| p.own_period(40, f)), [20, 17, 20], "round(own rate / network frequency)");
        // Past the last own sample (5 ms): falls to 0 within one period.
        assert_eq!(at(10), 5.0);
        assert_eq!(at(11), 2.5);
        assert_eq!(at(12), 0.0);
        assert_eq!(at(19), 0.0);
        // The vector phasor scans from own index 0: before the
        // paste j wraps, v(j) = 0 and frac ≈ 1 — about the first entry.
        let cache: Vec<num_complex::Complex64> = vals.iter().map(|&v| num_complex::Complex64::new(v, -v)).collect();
        let ph = |k: usize| p.phasor_at(k, &cache);
        assert_eq!(ph(2), cache[0]);
        assert_eq!(ph(5), num_complex::Complex64::new(2.5, -2.5));
        assert!((ph(0) - cache[0]).norm() < 1e-6 && ph(0).re > 1.0, "{:?}", ph(0));
        assert_eq!((ph(10), ph(11), ph(12)), (cache[4], cache[4] / 2.0, num_complex::Complex64::default()));
        let mut nan = cache.clone();
        nan[1].im = f64::NAN;
        assert_eq!(p.phasor_at(4, &nan), num_complex::Complex64::default(), "a NaN part reads 0");
        // The own step past the end is not rounded.
        assert_eq!(own_time_us(&own, 3000.0, 5), 4000.0 + 1e6 / 3000.0);
        assert_eq!(time_us(&own, 3000.0, 5), 4333.0);
    }

    #[test]
    fn pasted_times_and_positions() {
        // Record at 1 kHz (1000 µs), a paste at 2 kHz shifted by 2.5 ms.
        let rec: Vec<f64> = (0..10).map(|i| f64::from(i) / 1000.0).collect();
        let own: Vec<f64> = (0..8).map(|i| f64::from(i) / 2000.0).collect();
        assert_eq!(time_us(&rec, 1000.0, 9), 9000.0);
        assert_eq!(time_us(&rec, 1000.0, 11), 11000.0, "extrapolated");
        let p = PastedTimes { own: &own, own_rate: 2000.0, rec: &rec, rec_rate: 1000.0, offset: 0.0025 };
        assert_eq!(p.ratio(), 0.5);
        assert_eq!(p.first(0, 8), 0, "the paste starts after the view's left edge");
        // View from sample 4 (4 ms): the first pasted sample at ≥ 1.5 ms own.
        assert_eq!(p.first(4, 8), 3);
        // f = 1: 25 px per record sample. Own 0 → 2.5 ms → 62.5 px → 63.
        assert_eq!(p.xs(0, 3, 0, 1.0), [63.0, 75.0, 88.0]);
        assert_eq!(p.xs(3, 4, 4, 1.0), [0.0]);
        // ⌈100 / (25·1·0.5)⌉ = 8 → min(8, 8 + 0); digital ⌊11·min(13, 8)/10⌋.
        assert_eq!(p.analog_end(8, 0, 1.0, 100.0), 8);
        assert_eq!(p.digital_end(8, 0, 0, 1.0, 100.0), 8);
        assert_eq!(p.digital_end(8, 10, 0, 1.0, 100.0), 14, "N < s: no clamp");
    }

    /// #527: a pasted channel at a damaged rate, the view past its samples: what the painters visit stays within its
    /// own samples' length, so a frame's points neither fill the memory nor take for ever.
    #[test]
    fn a_damaged_pasted_rate_visits_no_more_than_the_channel() {
        let rec: Vec<f64> = (0..10_000).map(|i| f64::from(i) / 1000.0).collect();
        let own = vec![0.0; 100];
        let p = PastedTimes { own: &own, own_rate: 1e12, rec: &rec, rec_rate: 1000.0, offset: 0.0 };
        // The view at record sample 5000, past the channel's 100.
        let k = 100;
        assert!(p.digital_end(100, 5000, k, 1.0, 1000.0) <= 216);
        assert!(p.analog_end(100, k, 1.0, 1000.0) <= 100);
        assert_eq!(p.first(5000, 100), 100, "the view past the channel: no sample of it, and the search ends");
    }

    /// #527: a readout past the end of a pasted channel at a damaged rate stays just past its samples, so what reads
    /// it allocates nothing near the channel's "own period" count.
    #[test]
    fn a_readout_past_a_damaged_pasted_channel_stays_near_its_end() {
        let rec: Vec<f64> = (0..3000).map(|i| f64::from(i) / 1000.0).collect();
        let own: Vec<f64> = (0..100).map(|i| f64::from(i) * 1e-8).collect();
        let cache = vec![num_complex::Complex64::new(1.0, 1.0); 100];
        for rate in [1e8, 2e9, f64::INFINITY, -1000.0] {
            let p = PastedTimes { own: &own, own_rate: rate, rec: &rec, rec_rate: 1000.0, offset: 0.0 };
            let (j, i, frac) = p.bracket(2900, 100);
            assert!(j >= 100 && i <= 100 + PASTED_REACH + 2 && frac == 0.0, "{rate}: {j} {i} {frac}");
            assert_eq!(p.value_at(2900, 100, &|_| 1.0), 0.0, "{rate}");
            assert_eq!(p.phasor_at(2900, &cache), num_complex::Complex64::default(), "{rate}");
        }
    }

    /// #527: a pasted channel's times far past the record (a damaged, extremely low rate): placing its samples ends.
    #[test]
    fn a_pasted_sample_far_past_the_record_is_placed() {
        let rec: Vec<f64> = (0..10).map(|i| f64::from(i) / 1000.0).collect();
        let own = [0.0, 1e9];
        let p = PastedTimes { own: &own, own_rate: 1e-9, rec: &rec, rec_rate: 1000.0, offset: 0.0 };
        let xs = p.xs(0, 2, 0, 1.0);
        assert_eq!(xs[0], 0.0);
        assert!(xs[1] > 1e9, "far right of any window: {xs:?}");
    }

    #[test]
    fn pasted_digital_rectangles() {
        let v = [false, true, true, false, true, true];
        let on = |i: usize| v.get(i).copied().unwrap_or(false);
        let xs = [0.0, 10.0, 20.0, 30.0, 40.0, 50.0];
        // A run closes at the off sample's x; the last sample of the channel adds 4.
        assert_eq!(pasted_digital_runs(&on, 6, 0, &xs, 4.0), [(10.0, 30.0), (40.0, 54.0)]);
        // The last visited sample closes an open run.
        assert_eq!(pasted_digital_runs(&on, 6, 0, &xs[..3], 4.0), [(10.0, 20.0)]);
    }

    #[test]
    fn analog_draws_ceil_w_over_k_samples() {
        // 25 px per sample, 100 px plot: offsets 0..3 (no point at R).
        assert_eq!(drawn_last(480, 10, 1.0, 100.0, 1.0), Some(13));
        assert_eq!(drawn_last(12, 10, 1.0, 100.0, 1.0), Some(11), "the data end");
        // A lane whose own rate is half the record's: twice as few samples visited.
        assert_eq!(drawn_last(480, 10, 1.0, 100.0, 2.0), Some(11));
        assert_eq!(drawn_last(480, 10, 1.0, 100.0, 0.5), Some(17));
        assert_eq!((lane_ratio(2450.0, 0.0), lane_ratio(2450.0, 1225.0)), (1.0, 2.0));
        assert_eq!(drawn_last(10, 10, 1.0, 100.0, 1.0), None);
    }

    #[test]
    fn aliased_polyline_runs_as_gdi_draws_them() {
        let p = |v: &[(f32, f32)]| v.iter().map(|&(x, y)| Pos2::new(x, y)).collect::<Vec<_>>();
        let r = |runs: Vec<Rect>| runs.iter().map(|r| (r.left() as i32, r.top() as i32, r.bottom() as i32)).collect::<Vec<_>>();
        // A horizontal segment: one pixel per column, the end left out.
        assert_eq!(r(aliased_runs(&p(&[(0.0, 5.0), (3.0, 5.0)]), 1.0)), [(0, 5, 6), (1, 5, 6), (2, 5, 6)]);
        // Vertical: one run, the end left out; the next segment goes on.
        assert_eq!(r(aliased_runs(&p(&[(2.0, 1.0), (2.0, 5.0), (2.0, 9.0)]), 1.0)), [(2, 1, 9)]);
        // A steep step to the next column: half in each.
        assert_eq!(r(aliased_runs(&p(&[(0.0, 0.0), (1.0, 4.0)]), 1.0)), [(0, 0, 2), (1, 2, 4)]);
        // Many samples in one column: the column's envelope as one run.
        let dense: Vec<Pos2> = (0..100).map(|i| Pos2::new(10.0 + i as f32 * 0.004, if i % 2 == 0 { 0.0 } else { 20.0 })).collect();
        assert_eq!(r(aliased_runs(&dense, 1.0)), [(10, 0, 21)]);
    }

    /// The 1 px line's cells of the rows `0..100` (a view): what a lane shows of a curve.
    fn cells_in_view(pts: &[(f32, f32)]) -> std::collections::BTreeSet<(i64, i64)> {
        let pts: Vec<Pos2> = pts.iter().map(|&(x, y)| Pos2::new(x, y)).collect();
        let mut set = std::collections::BTreeSet::new();
        for r in aliased_runs(&pts, 1.0) {
            for y in (r.top().max(0.0) as i64)..(r.bottom().min(100.0) as i64) {
                set.insert((r.left() as i64, y));
            }
        }
        set
    }

    /// #526: a vertex absurdly far off the view (the row of a finite sample of 1e30) is drawn as one that is only far:
    /// the same pixels in view, whichever way it points and wherever it is in the line.
    #[test]
    fn an_absurd_vertex_is_drawn_like_a_merely_far_one() {
        for sign in [-1.0f32, 1.0] {
            let (far, absurd) = (sign * 1e6, sign * 1e30);
            for line in [
                // In the middle, first, last; two in a row.
                &[(0.0, 40.0), (1.0, f32::NAN), (2.0, 60.0)][..],
                &[(0.0, f32::NAN), (1.0, 40.0), (2.0, 60.0)],
                &[(0.0, 40.0), (1.0, 60.0), (2.0, f32::NAN)],
                &[(0.0, 40.0), (1.0, f32::NAN), (2.0, f32::NAN), (3.0, 60.0)],
                // A column apart, several columns apart, within one column.
                &[(0.0, 40.0), (7.0, f32::NAN), (20.0, 60.0)],
                &[(5.0, 40.0), (5.2, f32::NAN), (5.4, 60.0)],
            ] {
                let with = |v: f32| line.iter().map(|&(x, y)| (x, if y.is_nan() { v } else { y })).collect::<Vec<_>>();
                let want = cells_in_view(&with(far));
                assert!(!want.is_empty());
                assert_eq!(cells_in_view(&with(absurd)), want, "{:?}", with(absurd));
            }
        }
        // Neighbours absurd on opposite sides, equally far: the line crosses the view, changing columns at row 0.
        for sign in [-1.0f32, 1.0] {
            let line = |a: f32| [(0.0, -sign * a), (1.0, sign * a)];
            let got = cells_in_view(&line(1e30));
            assert_eq!(got, cells_in_view(&line(1e6)));
            assert!((0..100).all(|y| got.iter().any(|c| c.1 == y)), "every row of the view: {got:?}");
        }
        // Unequally far: the change of column lies where the straight line has it, far off the view, so one column
        // takes all the rows in view.
        assert_eq!(cells_in_view(&[(0.0, -3e10), (1.0, 1e10)]), (0..100).map(|y| (1, y)).collect());
        assert_eq!(cells_in_view(&[(0.0, -1e10), (1.0, 3e10)]), (0..100).map(|y| (0, y)).collect());
    }

    /// #526: the arithmetic that takes any length changes no pixel of a segment the plain `i64` one could work out:
    /// random segments against that one, kept here as it was.
    #[test]
    fn every_segment_that_did_not_overflow_keeps_its_rectangles() {
        fn plain(from: (i64, i64), to: (i64, i64)) -> Vec<(i64, i64, i64)> {
            let ((x0, y0), (x1, y1)) = (from, to);
            let rhu = |a: i64, b: i64| (2 * a + b).div_euclid(2 * b);
            let (dx, dy) = (x1 - x0, y1 - y0);
            let (adx, n) = (dx.abs(), dx.abs().max(dy.abs()));
            let y_at = |s: i64| y0 + dy.signum() * rhu(dy.abs() * s, n);
            let mut out: Vec<(i64, i64, i64)> = Vec::new();
            let mut span = |x: i64, a: i64, b: i64| out.push((x, a.min(b), a.max(b)));
            if dy.abs() > adx {
                for k in 0..=adx {
                    let lo = if k == 0 { 0 } else { ((2 * k - 1) * n).div_euclid(2 * adx) + i64::from(((2 * k - 1) * n).rem_euclid(2 * adx) != 0) };
                    let hi = (((2 * k + 1) * n).div_euclid(2 * adx) + i64::from(((2 * k + 1) * n).rem_euclid(2 * adx) != 0) - 1).min(n - 1);
                    if lo <= hi {
                        span(x0 + dx.signum() * k, y_at(lo), y_at(hi));
                    }
                }
            } else {
                for s in 0..n {
                    span(x0 + dx.signum() * s, y_at(s), y_at(s));
                }
            }
            out
        }
        let mut seed = 0x9E37_79B9_7F4A_7C15u64;
        let mut rand = |span: i64| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed % (2 * span as u64 + 1)) as i64 - span
        };
        for i in 0..20_000 {
            // Rows of every size up to where the plain one overflows.
            let ys = [50, 2000, 1 << 20, 1 << 29][i % 4];
            let from = (rand(40), rand(ys));
            let to = (from.0 + rand(if i % 8 < 4 { 3 } else { 60 }), rand(ys));
            let mut got = Vec::new();
            let mut pen = RunPen::new(1.0, 1.0);
            let mut out = |r: Rect| got.push(r);
            // (The vertices as integers: `f32` would round the large rows.)
            pen.last = Some(from);
            if from.0 != to.0 {
                pen.segment(from, to, &mut out);
            } else if from.1 != to.1 {
                pen.span(from.0, from.1, to.1 - (to.1 - from.1).signum(), &mut out);
            }
            pen.end_run(&mut out);
            // The plain spans, joined into runs and made rectangles here: nothing of the pen's own, so none of its
            // limits.
            let spans = if from.0 != to.0 {
                plain(from, to)
            } else if from.1 != to.1 {
                let last = to.1 - (to.1 - from.1).signum();
                vec![(from.0, from.1.min(last), from.1.max(last))]
            } else {
                Vec::new()
            };
            let mut runs: Vec<(i64, i64, i64)> = Vec::new();
            for (x, a, b) in spans {
                match runs.last_mut() {
                    Some((cx, lo, hi)) if *cx == x && a <= *hi + 1 && b >= *lo - 1 => (*lo, *hi) = ((*lo).min(a), (*hi).max(b)),
                    _ => runs.push((x, a, b)),
                }
            }
            let want: Vec<Rect> = runs.iter().map(|&(x, lo, hi)| Rect::from_min_max(Pos2::new(x as f32, lo as f32), Pos2::new(x as f32 + 1.0, hi as f32 + 1.0))).collect();
            assert_eq!(got, want, "{from:?} -> {to:?}");
        }
    }

    /// #526: a run of a million rows goes out whole, through [`RunPen::line_to`] as a curve does.
    #[test]
    fn a_long_run_goes_out_whole() {
        for sign in [1.0f32, -1.0] {
            let runs = aliased_runs(&[Pos2::new(0.0, 0.0), Pos2::new(0.0, sign * 1e6)], 1.0);
            let want = if sign > 0.0 { (0.0, 1e6) } else { (-1e6 + 1.0, 1.0) };
            assert_eq!(runs.iter().map(|r| (r.top(), r.bottom())).collect::<Vec<_>>(), [want]);
        }
    }

    /// #526: two neighbours past what the pen holds, unequally far, change column where the straight line has it.
    #[test]
    fn two_unequally_absurd_neighbours_cross_the_view_where_the_line_does() {
        let column = |x: i64| (0..100).map(|y| (x, y)).collect::<std::collections::BTreeSet<_>>();
        for sign in [1.0f32, -1.0] {
            // Near the far end of the hundred columns, as the same line with rows the integers hold.
            let held = cells_in_view(&[(0.0, -sign * 1e17), (100.0, sign * 1e12)]);
            assert_eq!(held, column(100));
            assert_eq!(cells_in_view(&[(0.0, -sign * 1e30), (100.0, sign * 1e25)]), held);
            // The nearer end is not brought into the view when the factor would shrink it there.
            assert_eq!(cells_in_view(&[(0.0, -sign * 3e38), (100.0, sign * 1e19)]), held);
        }
        // The vertex keeps its own place for both segments it ends.
        let three = cells_in_view(&[(0.0, -1e30), (100.0, 1e25), (200.0, -1e30)]);
        assert!(three.iter().all(|c| (99..=101).contains(&c.0)), "{three:?}");
    }

    /// The pen of `aliased_runs`: a `w` x `w` square on each pixel of the 1 px line, offset by `⌊(w − 1) / 2⌋` on both
    /// axes, so the rectangles are the same ones (one per run, whole pixels) and the thick line covers exactly the
    /// 1 px line grown by that square.
    #[test]
    fn the_pen_of_the_aliased_runs_is_a_whole_pixel_square_on_the_one_pixel_line() {
        let pts: Vec<Pos2> = (0..60).map(|i| Pos2::new(3.0 + i as f32 * 1.7, 30.0 + 25.0 * (i as f32 * 0.9).sin())).collect();
        let cells = |runs: &[Rect]| -> std::collections::BTreeSet<(i32, i32)> {
            let mut set = std::collections::BTreeSet::new();
            for r in runs {
                for x in r.left() as i32..r.right() as i32 {
                    for y in r.top() as i32..r.bottom() as i32 {
                        set.insert((x, y));
                    }
                }
            }
            set
        };
        let one = aliased_runs(&pts, 1.0);
        for w in [1.0f32, 2.0, 3.0, 4.0] {
            let thick = aliased_runs(&pts, w);
            assert_eq!(thick.len(), one.len(), "the same mesh of rectangles at w = {w}");
            assert!(thick.iter().all(|r| [r.left(), r.top(), r.right(), r.bottom()].iter().all(|v| v.fract() == 0.0)), "whole pixels");
            let off = ((w - 1.0) / 2.0).floor() as i32;
            let mut want = std::collections::BTreeSet::new();
            for (x, y) in cells(&one) {
                for dx in 0..w as i32 {
                    for dy in 0..w as i32 {
                        want.insert((x - off + dx, y - off + dy));
                    }
                }
            }
            assert_eq!(cells(&thick), want, "w = {w}: the 1 px line grown by the pen, centred");
        }
        // A horizontal stretch: w rows, centred on the line's pixel row.
        let flat = aliased_runs(&[Pos2::new(0.0, 10.0), Pos2::new(4.0, 10.0)], 3.0);
        assert!(flat.iter().all(|r| r.top() == 9.0 && r.bottom() == 12.0), "{flat:?}");
    }

    /// #383: off Windows at egui's fractional scale (1.25 / 1.5 device pixels a point) the curve's runs lie on whole
    /// device pixels: every edge times `ppp` is whole, the pen is `round(w · ppp)` device pixels, and the runs are those of
    /// the line drawn in device pixels. At one pixel a point they are [`aliased_runs`] itself.
    #[test]
    fn the_aliased_runs_lie_on_whole_device_pixels_at_a_fractional_scale() {
        let pts: Vec<Pos2> = (0..60).map(|i| Pos2::new(3.0 + i as f32 * 1.7, 30.0 + 25.0 * (i as f32 * 0.9).sin())).collect();
        assert_eq!(aliased_runs_at(&pts, 2.0, 1.0), aliased_runs(&pts, 2.0));
        for ppp in [1.25f32, 1.5, 2.0] {
            for w in [1.0f32 / ppp, 1.0, 2.0] {
                let runs = aliased_runs_at(&pts, w, ppp);
                let dev: Vec<Pos2> = pts.iter().map(|p| Pos2::new(p.x * ppp, p.y * ppp)).collect();
                let want = aliased_runs(&dev, (w * ppp).round().max(1.0));
                assert_eq!(runs.len(), want.len(), "ppp {ppp}, w {w}");
                for (r, d) in runs.iter().zip(&want) {
                    let e = [r.left(), r.top(), r.right(), r.bottom()].map(|v| v * ppp);
                    assert!(e.iter().all(|v| (v - v.round()).abs() < 1e-3), "ppp {ppp}, w {w}: {r:?} is off the device grid");
                    assert_eq!(e.map(f32::round), [d.left(), d.top(), d.right(), d.bottom()], "ppp {ppp}, w {w}");
                }
            }
        }
        // A pen of under a point (one device pixel at 1.25) is not moved off its column.
        crate::dpi::with_device(1.25, || assert_eq!(DigitalPx { w: 0.8, tail: 4.0 }.tick_left(10.0), 10.0));
        crate::dpi::with_device(1.5, || assert_eq!(DigitalPx { w: 2.0 / 1.5, tail: 4.0 }.tick_left(10.0), 10.0));
        crate::dpi::with_device(1.25, || assert_eq!(DigitalPx { w: 2.4, tail: 4.0 }.tick_left(10.0), 10.0 - 0.8));
    }

    /// The digital painters' pixel sizes: `UNIT` is the 100 % one (run end 1, data-end stub 4, tick 1 wide); at a scale
    /// the run end and the ticks are `w` and the stub `tail`, a tick centred on its column.
    #[test]
    fn the_digital_runs_take_their_pixel_sizes() {
        let s = [false, true, true, false, false, true, true, true];
        let on = |i: usize| s.get(i).copied().unwrap_or(false);
        let px = DigitalPx { w: 2.0, tail: 8.0 };
        assert_eq!(digital_shapes(&on, s.len(), 0, 1.0, 1000.0, px).runs, vec![(25.0, 77.0), (125.0, 183.0)]);
        let big: Vec<bool> = (0..4000).map(|i| (i / 3) % 2 == 0).collect();
        let on2 = |i: usize| big.get(i).copied().unwrap_or(false);
        let a = digital_shapes(&on2, big.len(), 0, 0.01, 2000.0, DigitalPx::UNIT);
        let b = digital_shapes(&on2, big.len(), 0, 0.01, 2000.0, px);
        assert_eq!(a.ticks, b.ticks, "the columns are the time scale: they do not move");
        assert_eq!(a.runs.len(), b.runs.len());
        let xs = [1.0f32, 25.0];
        assert_eq!(pasted_digital_runs(&|i| i == 1, 2, 0, &xs, 8.0), [(25.0, 33.0)]);
        assert_eq!([1.0, 2.0, 3.0, 4.0].map(|w| DigitalPx { w, tail: 4.0 }.tick_left(10.0)), [10.0, 10.0, 9.0, 9.0]);
        for (dpi, w, tail) in [(96, 1.0, 4.0), (144, 2.0, 6.0), (158, 2.0, 7.0), (192, 2.0, 8.0)] {
            crate::dpi::set(dpi);
            assert_eq!(DigitalPx::now(), DigitalPx { w, tail }, "{dpi} dpi");
        }
        crate::dpi::set(96);
    }

    #[test]
    fn digital_runs_and_columns() {
        let s = [false, true, true, false, false, true, true, true];
        let on = |i: usize| s.get(i).copied().unwrap_or(false);
        // k = 25: run 1..2 ends at the off sample 3 → trunc(3·25) + 1;
        // run 5..7 reaches the data end → +4.
        let d = digital_shapes(&on, s.len(), 0, 1.0, 1000.0, DigitalPx::UNIT);
        assert_eq!(d.runs, vec![(25.0, 76.0), (125.0, 179.0)]);
        assert!(d.ticks.is_empty());
        // Zoomed out (k = 0.25): 1-px columns, mixed columns get a tick.
        let big: Vec<bool> = (0..4000).map(|i| (i / 3) % 2 == 0).collect();
        let on2 = |i: usize| big.get(i).copied().unwrap_or(false);
        let d = digital_shapes(&on2, big.len(), 0, 0.01, 2000.0, DigitalPx::UNIT);
        assert!(!d.ticks.is_empty());
        assert!(d.runs.iter().all(|r| r.1 >= r.0));
        // k = 0.25, 401 samples: P = 100 columns of r = 4 samples; on at
        // 10..=21 → columns 2..5 OR to one run ending at column 6, columns
        // 2 (8..11) and 5 (20..23) mix on and off.
        let on3 = |i: usize| (10..=21).contains(&i) && i < 401;
        let d = digital_shapes(&on3, 401, 0, 0.01, 2000.0, DigitalPx::UNIT);
        assert_eq!(d.runs, vec![(2.0, 6.0)]);
        assert_eq!(d.ticks, vec![2.0, 5.0]);
    }

    /// The channel area's own scale (display scale times item 35): the margins of `value_y` / `y_value` / `level_y`
    /// (5 and 10 at 100 %) scale with it and stay each other's inverse; the ruler's heights and tick lengths grow, the
    /// time axis follows it too (pitch `25·kz`), and the label stride stays 4 at every scale.
    #[test]
    fn the_channel_area_scale_moves_margins_ticks_and_the_label_stride() {
        crate::dpi::set(96);
        assert_eq!((label_stride(), ruler_h(), diff_band_h()), (4, 30.0, 45.0));
        for (dpi, zoom) in [(96, 1.0), (120, 1.0), (158, 1.0), (96, 2.0), (158, 1.5), (192, 2.0)] {
            crate::dpi::set(dpi);
            crate::dpi::with_zoom(zoom, || {
                let (m5, m10) = (crate::dpi::zs(5.0), crate::dpi::zs(10.0));
                let h = crate::dpi::zs(93.0);
                // The extremes sit on the margins, the inverse maps back.
                assert_eq!(value_y(0.0, 100.0, h, 0.0, 4.0), 100.0 + h - m5, "{dpi} dpi, zoom {zoom}");
                assert_eq!(value_y(4.0, 100.0, h, 0.0, 4.0), 100.0 + h - m5 - (h - m10), "{dpi} dpi, zoom {zoom}");
                assert!((y_value(100.0 + h - m5, 100.0, h, 0.0, 4.0)).abs() < 1e-9);
                let ly = level_y(2.0, 0.0, h, 0.0, 4.0, false).unwrap();
                assert!((ly.draw - (h - m5 - (h - m10) / 2.0).trunc()).abs() < 1.0, "{dpi} dpi, zoom {zoom}");
                let ticks = ruler_ticks(0.0, 400.0);
                assert_eq!((ticks[0].len, ticks[2].len, ticks[1].len), (crate::dpi::zs(10.0), crate::dpi::zs(7.0), crate::dpi::zs(5.0)));
                assert_eq!(ticks[1].x, (25.0 * crate::dpi::kz()).round(), "the pitch follows the work-area scale");
                assert_eq!((ruler_h(), diff_band_h()), (crate::dpi::zs(30.0), crate::dpi::zs(45.0)));
                // The label stride is the 100 % rule at every scale.
                assert_eq!(label_stride(), 4, "{dpi} dpi, zoom {zoom}");
                assert!(ruler_ticks(0.0, 800.0).iter().filter(|t| t.labelled).all(|t| t.i % 4 == 0));
                let px = 25.0 * f64::from(crate::dpi::kz());
                assert_eq!(px_per_sample(), px);
                assert_eq!(x_of(3.0, 1, 1.0, 10.0), 10.0 + (2.0 * px).round() as f32, "{dpi} dpi, zoom {zoom}");
            });
        }
        crate::dpi::set(96);
    }

    /// Thin lines are whole device pixels: 1 / 2 / 2 / 2 / 2 at 100 / 150 / 165 / 175 / 200 % and 3 from 250 %.
    #[test]
    fn line_widths_are_whole_pixels() {
        for (dpi, zoom, w) in [(96, 1.0, 1.0), (120, 1.0, 1.0), (144, 1.0, 2.0), (158, 1.0, 2.0), (168, 1.0, 2.0), (192, 1.0, 2.0), (96, 2.5, 3.0), (192, 1.25, 3.0), (96, 0.75, 1.0)] {
            crate::dpi::set(dpi);
            crate::dpi::with_zoom(zoom, || assert_eq!(line_w(), w, "{dpi} dpi, zoom {zoom}"));
        }
        crate::dpi::set(96);
        // A 1 px line keeps its coordinate; wider ones start on the pixel row of it.
        assert_eq!((px_at(10.5, 1.0), px_at(10.5, 2.0), px_at(10.0, 3.0)), (10.5, 11.0, 11.5));
    }
}
