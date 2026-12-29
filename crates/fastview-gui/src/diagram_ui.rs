//! The diagram windows painted and driven: the circle / differential plane
//! (grid, characteristics, loci, legend, readout), the vector diagram,
//! the frequency diagram, the vertical pane toolbars,
//! the context menus, the pair dialog and the
//! frequency settings dialog. Painted with egui's painter: no free pan,
//! box zoom or egui legend — only the plane's own (z, ox, oy) model.
//!
//! Each diagram has a paint for the screen (`diagwin`'s `vector_pane`, `plane_ui`,
//! `frequency_ui`: painted and driven) and one for the
//! page (`vector_page`, `plane_page`, `frequency_page`: the printed page and the copied picture, no input). They share
//! a painter while they look alike; a window that gets a look of its own leaves the shared painter to the page.

use crate::app::{App, ChanKey, Doc, Pane, PaneId};
use crate::diaginst::{Shown, VisorChoice};
use crate::i18n::{tr, tr_args};
use crate::diagram::{self as dg, ChanPair, DiagCmd, MenuChan, PlaneView, WheelAct};
use crate::popmenu::{self, Entry, Mark, PopMenu};
use crate::oscgeom::PixelLines;
use crate::widgets::scrollbar::{paint_scroll_bar, thumb_thickness, BarPaint};
use eframe::egui::{self, Color32, FontId, Pos2, Rect, Stroke, Vec2};
use fvb_core::geom::Shape;
use num_complex::Complex64;

/// A diagram window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Window {
    Vector,
    Circle,
    Diff,
    Freq,
}

impl Window {
    /// The window of a diagram type.
    pub fn of(kind: Pane) -> Window {
        match kind {
            Pane::Vector => Window::Vector,
            Pane::Circle => Window::Circle,
            Pane::Differential => Window::Diff,
            Pane::Frequency => Window::Freq,
        }
    }
}

/// Which menu is open: the whole context menu, one submenu popped from
/// a toolbar drop-down («Канали»), or a list of a window in the new style.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuKind {
    Full,
    Channels,
    List(crate::diagwin::ListId),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OpenMenu {
    /// The pane whose menu it is.
    pub pane: PaneId,
    pub kind: MenuKind,
    pub pm: PopMenu,
    /// A list's button as its toolbar drew it last, and in which pass: the list hangs under it, and closes when the
    /// toolbar is no longer drawn.
    pub button: Option<(Rect, u64)>,
}

impl OpenMenu {
    /// The window of its pane's type.
    pub fn win(&self) -> Window {
        Window::of(self.pane.kind)
    }
}

/// What a plane's mouse drags carry between frames (#424).
#[derive(Debug, Clone, Copy, Default)]
struct PlaneDrag {
    /// Where the right button went down while a zoom rectangle is being drawn.
    start: Option<Pos2>,
    /// The pointer has gone past the click distance: it is a drag, and its rectangle is drawn.
    active: bool,
    /// Esc was pressed: the rectangle is dropped, the release zooms nothing.
    cancelled: bool,
    /// Where the middle button's drag last saw the pointer.
    mid: Option<Pos2>,
    /// The middle drag's pointer movement not yet worth a whole cell.
    pan: Vec2,
}

/// What the last paint of a plane measured, for the toolbar's zoom / pan
/// commands (which are checked against the current layout).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlaneGeom {
    pub w: i32,
    pub h: i32,
    /// The span the pan limit counts in: client
    /// − 6, top + 5, bottom − 20 always — the readout table not subtracted.
    pub pan: (i32, i32),
    pub max: [f64; 2],
    pub char_max: f64,
    /// The zoom gate's own rectangle: the client
    /// deflated by 8 px left / right and 16 px top / bottom
    /// (`InflateRect(−8, −16)`) — not the painted
    /// plane.
    pub gate: (i32, i32),
    /// Where the paint put the plane: `None` on a geometry made up for a command.
    pub map: Option<PlaneMap>,
    /// What the plane's unzoomed view could show, for the pan limits of a zoomed one (diff-pan).
    pub unzoomed: Option<dg::Unzoomed>,
}

/// How a paint mapped the plane to the screen: the grid's frame, the origin and each scale's units per cell and
/// pixels per unit (Ω, power).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlaneMap {
    pub frame: Rect,
    pub origin: Pos2,
    pub upc: [f64; 2],
    pub ppu: [Option<f64>; 2],
}

impl PlaneGeom {
    /// The pan limits of `view` on this geometry ([`dg::pan_limits`]), x then y.
    fn limits(&self, view: &PlaneView) -> (i32, i32) {
        dg::pan_limits(view.z, self.pan, &view.scale(self.w, self.h, self.max, 1.0), self.unzoomed)
    }

    /// The gate's pixels per unit at zoom `z` on the zoom's scale ([`dg::zoom_scale`]: Ω, or power on a plane without
    /// an Ω scale, #431).
    fn ppu_at(&self, z: f64) -> Option<f64> {
        dg::plane_scale(self.gate.0, self.gate.1, z, self.max).ppu[dg::zoom_scale(self.max)]
    }
}

/// How a plane divides a client between its plot and what lies below it: the legend, or the readout table when there
/// is room for it.
#[derive(Debug, Clone, Copy)]
struct PlaneLayout {
    /// The readout asked for (0 none).
    readout: u8,
    /// The "Ay" extent in the pane font: a 13 px cell on screen, ⌊52s/5⌋ device px in print.
    text_h: f32,
    table_h: f32,
}

impl PlaneLayout {
    fn new(readout: u8, rows: usize) -> PlaneLayout {
        let text_h = match print_s() {
            Some(s) => (52.0 * s / 5.0).floor() / s,
            None => ds(13.0),
        };
        PlaneLayout { readout, text_h, table_h: (text_h + ds(6.0)) * rows as f32 + ds(12.0) }
    }

    /// The plot's rectangle, the pan spans and whether the readout table shows, in a client: client − 6 px, top + 5
    /// (splitter), bottom − legend (20) or − the readout table when there is room for a 120 px plot (the 5 and the 120
    /// in device pixels on paper too).
    fn place(&self, client: Rect) -> (Rect, (i32, i32), bool) {
        let mut rect = client.shrink(ds(6.0));
        rect.min.y += splitter_rows();
        let pan = (rect.width() as i32, (rect.height() - ds(20.0)) as i32);
        let table = self.readout != 0 && rect.height() - self.table_h >= dpx(120.0);
        rect.max.y -= if table { self.table_h } else { ds(20.0) };
        (rect, pan, table)
    }
}

/// What the scroll bars (`bars`) leave of a plane's window: they take client area while zoomed.
fn plane_client(full: Rect, bars: bool) -> Rect {
    if bars { Rect::from_min_max(full.min, full.max - Vec2::splat(scroll_w())) } else { full }
}

/// One paint of a plane laid out: where the plot, its grid and its origin are, its scale, and what the zooms and pans
/// are checked against. Everything the paint and the input after it read; neither changes it.
struct PlaneFrame {
    /// The plane's window, and what the scroll bars leave of it.
    full: Rect,
    client: Rect,
    /// The scroll bars' page and range ([`dg::scroll_range`]), `None` when they do not show.
    bars: Option<(i32, i32)>,
    layout: PlaneLayout,
    /// The plot's rectangle (the grid's frame is centred in it), its whole size, the pan spans, and whether the readout
    /// table is below it (else the legend).
    rect: Rect,
    w: i32,
    h: i32,
    pan: (i32, i32),
    table: bool,
    /// The zoom gate's rectangle ([`PlaneGeom::gate`]).
    gate: (i32, i32),
    /// The extents of the Ω and the power scale, and the larger of the characteristics' two.
    max: [f64; 2],
    char_max: f64,
    /// The print scale (1 on screen).
    ps: f32,
    /// The view is one a zoom rectangle left (#424): its scale need not be round.
    fitted: bool,
    sc: dg::PlaneScale,
    /// The plot's centre, the origin's offset from it in cells, and the origin.
    c: Pos2,
    oc: [f64; 2],
    origin: Pos2,
    /// The grid's frame, a whole number of cells.
    frame: Rect,
    /// The pens of the grid, the frame and the axes.
    grid_pen: Stroke,
    frame_pen: Stroke,
    axes_pen: Stroke,
    /// The area the plot's shapes may cover ([`plot_clip`]).
    plot: Rect,
    /// What the unzoomed view could show, and the pan limits: the plain ones, and past z = 1 as far as the unzoomed view
    /// (no bars, z = 1) could show.
    unzoomed: dg::Unzoomed,
    lim: (i32, i32),
}

impl PlaneFrame {
    /// Lays out `view` in the window `full` for the extents `max` (Ω, power) and `char_max`, at `ppp` device pixels a
    /// point. A round view zoomed past the characteristics' limit goes back to z = 1 (`bars` are still the ones it had).
    fn new(full: Rect, bars: Option<(i32, i32)>, layout: PlaneLayout, view: &mut PlaneView, max: [f64; 2], char_max: f64, ppp: f32) -> PlaneFrame {
        let client = plane_client(full, bars.is_some());
        let (rect, pan, table) = layout.place(client);
        let (w, h) = (rect.width() as i32, rect.height() as i32);
        let gate = (client.width() as i32 - ds(16.0) as i32, client.height() as i32 - ds(32.0) as i32);
        let ps = print_s().unwrap_or(1.0);
        let mut sc = view.scale(w, h, max, ps);
        // Device px against 800·s — in points against 800. Not in a view a zoom rectangle left, which goes
        // past it on purpose (#424; the plot is clipped to the grid).
        if view.fit.is_none() && dg::zoom_resets(char_max, sc.ppu[dg::zoom_scale(max)], f64::from(dk())) {
            view.z = 1.0;
            view.thumb = [None; 2];
            sc = dg::plane_scale_s(w, h, 1.0, max, ps);
        }
        let cell = sc.cell_pt;
        let c = Pos2::new(rect.left() + (w / 2) as f32, rect.top() + (h / 2) as f32);
        let oc = view.origin_cells();
        let origin = c + Vec2::new(oc[0] as f32 * cell, oc[1] as f32 * cell);
        let (nx, ny) = sc.half_cells;
        let (fx, fy) = (nx as f32 * cell, ny as f32 * cell);
        let frame = Rect::from_min_max(c - Vec2::new(fx, fy), c + Vec2::new(fx, fy));
        // Printed pens: grid (150,150,150) ⌊s/2⌋, frame
        // (50,50,50) and axes black ⌊2s/3⌋.
        let (grid_pen, frame_pen, axes_pen) = match print_look() {
            Some(s) => (dev_pen(s / 2.0, AXES), dev_pen(2.0 * s / 3.0, Color32::from_rgb(50, 50, 50)), dev_pen(2.0 * s / 3.0, Color32::BLACK)),
            None => (stroke(dline(1.0), GRID), stroke(dline(1.0), FRAME), stroke(dline(1.0), AXES)),
        };
        let plot = plot_clip(frame, client, frame_pen.width, ppp, dpx(1.0));
        let unzoomed = {
            let (r1, p1, _) = layout.place(full);
            dg::Unzoomed::of(r1.width() as i32, r1.height() as i32, p1, max, ps)
        };
        let lim = dg::pan_limits(view.z, pan, &sc, Some(unzoomed));
        PlaneFrame { full, client, bars, layout, rect, w, h, pan, table, gate, max, char_max, ps, fitted: view.fit.is_some(), sc, c, oc, origin, frame, grid_pen, frame_pen, axes_pen, plot, unzoomed, lim }
    }

    /// The world box the plot shows at `ppu` pixels a unit: left, bottom, right, top.
    fn world_box(&self, ppu: f64) -> (f64, f64, f64, f64) {
        let x = |x: f32| f64::from(x - self.origin.x) / ppu;
        let y = |y: f32| f64::from(self.origin.y - y) / ppu;
        (x(self.rect.left()), y(self.rect.bottom()), x(self.rect.right()), y(self.rect.top()))
    }

    /// What this paint measured, for the zoom and pan commands.
    fn geom(&self) -> PlaneGeom {
        let map = PlaneMap { frame: self.frame, origin: self.origin, upc: self.sc.upc, ppu: self.sc.ppu };
        PlaneGeom { w: self.w, h: self.h, pan: self.pan, max: self.max, char_max: self.char_max, gate: self.gate, map: Some(map), unzoomed: Some(self.unzoomed) }
    }
}

/// The pair dialog: the pair list being edited.
#[derive(Debug, Clone, PartialEq)]
pub struct PairDialog {
    /// The pane that opened it.
    pub pane: PaneId,
    pub diff: bool,
    pub pairs: Vec<ChanPair>,
    pub a: Option<String>,
    pub b: Option<String>,
    pub sel: Option<usize>,
    /// The list holds the focus: its selection `CHECKED` with `ACCENT` text, else `SUNKEN`
    /// (the selection stays shown without the focus; also after «Додати» / «Видалити»).
    pub list_focus: bool,
}

/// The frequency settings dialog («Налаштування частотної діаграми»).
#[derive(Debug, Clone, PartialEq)]
pub struct FreqDialog {
    /// The pane that opened it.
    pub pane: PaneId,
    pub percent: bool,
    pub use_rms: bool,
    /// The two int edits as typed (harmonics, periods).
    pub harmonics: String,
    pub periods: String,
    /// The field a refused OK left the focus in (0 periods, 1 harmonics).
    pub fail: Option<u8>,
    /// The enable state of the two «Нормалізація» radios:
    /// the dialog opens with them disabled in absolute mode; every
    /// click sets them — and their group frame, which
    /// looks the same either way — from the percent radio's check.
    pub radios_on: bool,
}

/// The frequency settings dialog's exchange on OK: the periods an int in
/// [1, N div (R div trunc f)], then the harmonics an int in [1,
/// trunc(R/f · 0.5) · periods] — N the record's samples, R its sample rate, f
/// the network frequency; the first failure shows its message
/// (`diag-error-int` / `diag-error-int-range`) and the dialog stays.
#[cfg(test)]
pub fn freq_dialog_exchange(periods: &str, harmonics: &str, n: usize, r: f64, f: f64) -> Result<(usize, usize), String> {
    freq_exchange_field(periods, harmonics, n, r, f).map_err(|e| e.1)
}

/// [`freq_dialog_exchange`] with the failing field (0 periods, 1 harmonics).
pub fn freq_exchange_field(periods: &str, harmonics: &str, n: usize, r: f64, f: f64) -> Result<(usize, usize), (u8, String)> {
    let int = |s: &str| crate::dialogs::parse_int_field(s).ok_or_else(|| tr("diag-error-int"));
    let range = |v: i32, max: i64| {
        if v < 1 || i64::from(v) > max {
            Err(tr_args("diag-error-int-range", &[("max", max.into())]))
        } else {
            Ok(v as usize)
        }
    };
    let spp = (r as u32).checked_div(f as u32).filter(|&s| s > 0).unwrap_or(1);
    let p = int(periods).and_then(|v| range(v, (n as u32 / spp) as i64)).map_err(|m| (0u8, m))?;
    let h = int(harmonics).and_then(|v| range(v, i64::from((r / f * 0.5) as i32) * p as i64)).map_err(|m| (1u8, m))?;
    Ok((p, h))
}

/// The diagram windows' menus and dialogs (each diagram's own state is its [`crate::diaginst::DiagramInst`]).
#[derive(Default)]
pub struct DiagState {
    pub menu: Option<OpenMenu>,
    pub serial: u64,
    /// A press that dismissed a menu is swallowed until the buttons are up.
    pub menu_eat: bool,
    pub pair_dlg: Option<PairDialog>,
    pub freq_dlg: Option<FreqDialog>,
}

const MENU_ID: &str = "fv_diag_menu";
const TEXT: Color32 = Color32::from_rgb(50, 50, 50);
const GRID: Color32 = Color32::from_rgb(230, 230, 230);
const FRAME: Color32 = Color32::from_rgb(200, 200, 200);
const AXES: Color32 = Color32::from_rgb(150, 150, 150);
const SCROLL_W: f32 = 16.0;

/// The plane windows' scroll bars at the system DPI: the system metric less the pixel the plane's own edge
/// takes (SM_CXVSCROLL 17 / 21 / 26 / 30 / 34, the bars 16 / 20 / 25 px at 100 / 125 / 150 % and one
/// less than the metric beyond): not the 100 % width scaled (24 at 150 %).
pub(crate) fn scroll_w() -> f32 {
    // One rule with the lanes' (MulDiv(17, dpi, 96)): less the plane's own edge pixel.
    if crate::dpi::unscaled() {
        SCROLL_W
    } else {
        crate::lanes::scroll_w() - 1.0
    }
}

fn stroke(w: f32, c: Color32) -> Stroke {
    Stroke::new(w.max(PIXEL.with(std::cell::Cell::get)), c)
}

thread_local! {
    /// While a diagram page prints: the integer scale
    /// `s = ⌊LOGPIXELSY(printer) / LOGPIXELSY(screen)⌋`; `None` on screen.
    static PRINT_S: std::cell::Cell<Option<f32>> = const { std::cell::Cell::new(None) };
    /// On a real print (not the preview's memory DC): the
    /// page origin relative to the diagram rect, in points.
    static PRINT_PAGE: std::cell::Cell<Option<Vec2>> = const { std::cell::Cell::new(None) };
    /// R's place on the whole-sheet canvas on a real print of the vector /
    /// frequency page (`None` otherwise).
    static PRINT_R: std::cell::Cell<Option<Rect>> = const { std::cell::Cell::new(None) };
    /// One pixel of the device drawn on, in points, while a page renders:
    /// GDI draws a pen thinner than a device pixel one pixel wide in its
    /// full colour (the preview's pens of a few printer pixels).
    static PIXEL: std::cell::Cell<f32> = const { std::cell::Cell::new(0.0) };
}

thread_local! {
    /// While a diagram page prints: the live panes' rectangles at 100 % (the page reads its pane's size at the
    /// layout's scale, #370); `None` on screen, where `pane_canvas` holds them.
    static PRINT_PANES: std::cell::RefCell<Option<Vec<(PaneId, Rect)>>> = const { std::cell::RefCell::new(None) };
}

/// Run `f` with the live panes' rectangles at 100 % for a printed page, restored on any exit (a panic too).
pub fn with_print_panes<R>(panes: Vec<(PaneId, Rect)>, f: impl FnOnce() -> R) -> R {
    struct Restore(Option<Vec<(PaneId, Rect)>>);
    impl Drop for Restore {
        fn drop(&mut self) {
            PRINT_PANES.with(|c| *c.borrow_mut() = self.0.take());
        }
    }
    let _restore = Restore(PRINT_PANES.with(|c| c.borrow_mut().replace(panes)));
    f()
}

/// Run `f` with R's place on the canvas, which is then the whole sheet (a
/// real print of the vector and frequency pages): the painter gets R as its
/// rect in the page DC and sets no clip, so what it paints past R — the
/// vector legend, the frequency separators — runs onto the page (#191).
pub fn with_print_rect<R>(r: Option<Rect>, f: impl FnOnce() -> R) -> R {
    let old = PRINT_R.with(|c| c.replace(r));
    let out = f();
    PRINT_R.with(|c| c.set(old));
    out
}

/// Run `f` with no pen thinner than `px` points (a device pixel).
pub fn with_pixel<R>(px: f32, f: impl FnOnce() -> R) -> R {
    let old = PIXEL.with(|c| c.replace(px));
    let r = f();
    PIXEL.with(|c| c.set(old));
    r
}

/// Run `f` with the print scale `s` set (the diagram painters' print
/// branches) and, on a real print, R's offset on the page in points.
pub fn with_print_scale<R>(s: Option<f32>, page: Option<Vec2>, f: impl FnOnce() -> R) -> R {
    let old = (PRINT_S.with(|c| c.replace(s)), PRINT_PAGE.with(|c| c.replace(page)));
    let r = f();
    PRINT_S.with(|c| c.set(old.0));
    PRINT_PAGE.with(|c| c.set(old.1));
    r
}

fn print_s() -> Option<f32> {
    PRINT_S.with(std::cell::Cell::get)
}

/// The print look's scale: the painters pick their print pens and the
/// frequency page layout by s ≠ 1, not by printing (each tests
/// `s == 1`) — a printer under 192 dpi gets the screen look.
fn print_look() -> Option<f32> {
    print_s().filter(|&s| s != 1.0)
}

/// A length given at 100 % on the screen, at the display scale (#155): `dpi::s`, whole pixels. On paper it is `v`
/// itself: the print arms never read the display scale (their sizes are fixed, in points).
fn ds(v: f32) -> f32 {
    if print_s().is_some() {
        v
    } else {
        crate::dpi::s(v)
    }
}

/// A line width given at 100 % on the screen, at the display scale in whole device pixels (`dpi::line`: on Windows
/// `dpi::s`; off Windows at egui's fractional scale whole device pixels too, #383). On paper it is `v` itself.
fn dline(v: f32) -> f32 {
    if print_s().is_some() {
        v
    } else {
        crate::dpi::line(v)
    }
}

/// Device pixels a point the screen's pixel-span painters work in: `dpi::device` on screen (egui's fractional scale off
/// Windows, #383), 1 on paper and where a point is a device pixel.
fn span_ppp() -> f32 {
    if print_s().is_some() {
        1.0
    } else {
        crate::dpi::device()
    }
}

/// A pixel-span painter's pen of `dline(1)` in its own whole pixels ([`span_ppp`]): `ds(1)` where a point is a device
/// pixel.
fn span_pen() -> f32 {
    let d = span_ppp();
    if d == 1.0 {
        ds(1.0)
    } else {
        (dline(1.0) * d).round().max(1.0)
    }
}

/// A screen coordinate in the pixel-span painters' whole pixels (truncated, as the 1:1 painters take it).
fn span_px(v: f32) -> i32 {
    (v * span_ppp()) as i32
}

/// The pixels of a line from `a` towards `b` (in points) in the span painters' pixels, for [`gdi_pixels`].
fn span_line(a: Pos2, b: Pos2) -> Vec<(i32, i32)> {
    line_pixels((span_px(a.x), span_px(a.y)), (span_px(b.x), span_px(b.y)))
}

/// The pixels of a circle about `c` of radius `r` (in points) in the span painters' pixels, for [`gdi_pixels`].
fn span_circle(c: Pos2, r: f32) -> Vec<(i32, i32)> {
    circle_pixels((span_px(c.x), span_px(c.y)), span_px(r))
}

/// The display scale on screen, 1 on paper (the 400 / 800 px zoom limits and the like).
fn dk() -> f32 {
    if print_s().is_some() {
        1.0
    } else {
        crate::dpi::k()
    }
}

/// `v` device pixels in points: the painters keep a few offsets in device
/// pixels unscaled on paper (the angle labels, the legend swatch, the
/// plane's top and its 120 px thresholds); on screen `v` at 100 % at the display scale.
fn dpx(v: f32) -> f32 {
    match print_s() {
        Some(s) => v / s,
        None => ds(v),
    }
}

/// The plane's top rows under the pane's splitter strip (1 px hairline + `dpi::s(5)`, `plane_strip_h` in
/// `views/char_pane.rs`): `s(5)` on screen (`ds(5)`), 5 device pixels on paper.
fn splitter_rows() -> f32 {
    match print_s() {
        Some(s) => 5.0 / s,
        None => ds(5.0),
    }
}

/// A pen `dev` device pixels wide (truncated; 0 draws one pixel), in
/// points: a print pen, or on screen the 100 % pen at the display scale.
fn dev_pen(dev: f32, c: Color32) -> Stroke {
    let s = print_s().unwrap_or(1.0);
    stroke(dline(dev.floor().max(1.0)) / s, c)
}

fn rgb((r, g, b): (u8, u8, u8)) -> Color32 {
    Color32::from_rgb(r, g, b)
}

/// The diagrams' font, an 11 px em on screen; printing takes 0.8 of the
/// screen size.
fn font() -> FontId {
    FontId::proportional(if print_s().is_some() { 11.0 * 0.8 } else { crate::dpi::font(11.0) })
}

/// A number of a plane a zoom rectangle left (#424), whose scale `step` (units per cell) need not be round: to three
/// significant digits of the step (1.37 for 1.3715…; the edges to the same decimals, 12.33), trailing zeros dropped,
/// never in exponent form, no «-0».
pub(crate) fn fit_num(v: f64, step: f64) -> String {
    if !v.is_finite() {
        return fvb_core::views::fmt_g(v);
    }
    let mag = if step.is_finite() && step != 0.0 { step.abs().log10().floor() } else { 0.0 };
    let d = (2.0 - mag).clamp(0.0, 15.0) as usize;
    let mut t = format!("{v:.d$}");
    if t.contains('.') {
        t = t.trim_end_matches('0').trim_end_matches('.').to_string();
    }
    if t == "-0" {
        t = "0".into();
    }
    t
}

/// A channel of the active document as the diagrams list it: analog
/// channels then computed ones (the computed channels list as analog
/// channels appended after the file's).
struct DChan {
    name: String,
    unit: String,
    /// The unit as the readouts show it.
    shown: fvb_core::units::Shown,
    color: Color32,
    analog: Option<usize>,
    computed: Option<usize>,
    /// A pasted channel waiting for «Об’єднати» (bit 14).
    pending: bool,
}

/// A channel in the «Канали» list of a diagram ([`App::diag_chans`]).
pub(crate) struct DiagChan {
    /// Its number for [`DiagCmd::ToggleChan`].
    pub idx: usize,
    pub name: String,
    pub color: Color32,
    /// Its unit is the ampere.
    pub current: bool,
    pub on: bool,
}

/// The analog-kind records in vector order (a pasted digital channel is
/// kind 1, after the analog ones).
fn doc_chans(d: &Doc) -> Vec<DChan> {
    d.kind0_order()
        .into_iter()
        .map(|k| match k {
            // The canonical unit, none in ADC mode.
            crate::app::ChanKey::Analog(i) | crate::app::ChanKey::Digital(i) => {
                let c = &d.osc.analog[i];
                let unit = if d.chans[i].adc_counts { String::new() } else { c.unit.clone() };
                let shown = fvb_core::units::Shown::file(&unit, c.per_second);
                DChan { name: c.id.clone(), unit, shown, color: d.chans[i].color, analog: Some(i), computed: None, pending: false }
            }
            crate::app::ChanKey::Computed(j) => {
                let c = &d.computed[j];
                DChan {
                    name: c.name.clone(),
                    unit: c.canon_unit().to_string(),
                    shown: fvb_core::units::Shown::computed(c.canon_unit()),
                    color: c.color,
                    analog: None,
                    computed: Some(j),
                    pending: d.pending_of(j).is_some(),
                }
            }
        })
        .collect()
}

/// Instantaneous value of a channel by name.
/// A channel's value per sample.
type Series<'a> = Box<dyn Fn(usize) -> f64 + 'a>;

fn inst_by_name<'a>(d: &'a Doc, name: &str) -> Option<(Series<'a>, Color32)> {
    if let Some(i) = d.osc.analog.iter().position(|c| c.id == name) {
        let kf = d.shown_k(i);
        return Some((Box::new(move |k| d.sample(i, k) * kf), d.chans[i].color));
    }
    let c = d.computed.iter().find(|c| c.name == name)?;
    Some((Box::new(move |k| c.samples.get(k).copied().unwrap_or(f64::NAN)), c.color))
}

/// The diagram flag of a channel for a window.
fn chan_flag(d: &Doc, w: Window, c: &DChan) -> bool {
    match (c.analog, c.computed, w) {
        (Some(i), _, Window::Vector) => d.chans[i].on_vector,
        (Some(i), _, Window::Freq) => d.chans[i].on_freq,
        (Some(i), _, _) => d.chans[i].on_circle,
        (_, Some(j), Window::Vector) => d.computed[j].on_vector,
        (_, Some(j), Window::Circle) => d.computed[j].on_circle,
        (_, Some(j), Window::Freq) => d.computed[j].on_freq,
        _ => false,
    }
}

/// Whether a diagram shows a channel: the record's flag for the first diagram of its type, a copy's own choice
/// for a copy.
fn shown_flag(sh: &Shown, c: &DChan) -> bool {
    match (c.analog, c.computed) {
        (Some(i), _) => sh.analog(i),
        (_, Some(j)) => sh.computed(j),
        _ => false,
    }
}

fn set_chan_flag(d: &mut Doc, w: Window, c: &DChan, v: bool) {
    if let Some(i) = c.analog {
        let c = &mut d.chans[i];
        match w {
            Window::Vector => c.on_vector = v,
            Window::Freq => c.on_freq = v,
            _ => c.on_circle = v,
        }
    } else if let Some(c) = c.computed.and_then(|j| d.computed.get_mut(j)) {
        match w {
            Window::Vector => c.on_vector = v,
            Window::Circle => c.on_circle = v,
            Window::Freq => c.on_freq = v,
            _ => {}
        }
    }
}

/// Is a channel listed in a window's «Канали» submenu.
fn listed(w: Window, c: &DChan) -> bool {
    match w {
        Window::Vector => dg::vector_unit_ok(&c.unit),
        // Formula channels by their walked unit like any other.
        Window::Circle => dg::circle_pane_unit_ok(&c.unit),
        // Every analog-kind record not pending a merge.
        Window::Freq => c.analog.is_some() || c.computed.is_some() && !c.pending,
        Window::Diff => false,
    }
}

/// One locus of a plane: name (legend), colour, power scale, the samples and
/// the values at cursor 1 / cursor 2.
struct Locus {
    name: String,
    /// The unit as the readout table shows it.
    unit: fvb_core::units::Shown,
    color: Color32,
    power: bool,
    pts: Vec<[f64; 2]>,
    c1: [f64; 2],
    c2: [f64; 2],
    /// Gets the cursor "+" marks (not an R/X pair).
    markers: bool,
    /// A differential pair's units, (Iдиф, Iгальм): its table shows each
    /// value in its own channel's unit.
    pair_units: Option<[fvb_core::units::Shown; 2]>,
}

/// The unit a channel's readout shows, by name.
fn shown_by_name(d: &Doc, name: &str) -> fvb_core::units::Shown {
    if let Some(c) = d.osc.analog.iter().find(|c| c.id == name) {
        return c.shown_unit();
    }
    d.computed.iter().find(|c| c.name == name).map(|c| fvb_core::units::Shown::computed(&c.unit)).unwrap_or_default()
}

/// The circle diagram's range: N..len,
/// or [min(c1,c2), max(c1,c2)] with «Діапазон між візирами»; both bounds
/// raised to N, then capped at the sample count itself — so the default
/// range ends one past the samples, at a (0, 0) point.
/// A channel's bins in the frequency diagram: its window is
/// round(own rate / 50) with an own rate, else the record's, and
/// the correction runs at that rate too.
/// The scale the frequency diagram's noise threshold is taken against (#93): the window's largest |sample|.
pub(crate) fn freq_magnitude(samples: &[f64], pos: usize, n: usize, periods: usize) -> f64 {
    fvb_core::views::window_magnitude(samples, pos, n * periods)
}

pub(crate) fn freq_bins(d: &Doc, samples: &[f64], who: Option<ChanKey>, own_rate: f64, pos: usize, periods: usize, k_max: usize) -> Vec<f64> {
    let mine = match who {
        Some(ChanKey::Analog(i)) => fvb_core::freqcorr::of(&d.osc).and_then(|cr| cr.for_chan(i)).map(|c| c.at_rate(own_rate)),
        // A formula channel is an analog record like the others: the correction
        // reads the record's selected frequency channel for it too (not a
        // frequency channel of its own), unless it is that channel itself.
        Some(ChanKey::Computed(j)) => d.computed_corr(j),
        _ => None,
    };
    fvb_core::freqcorr::spectrum(mine, samples, pos, d.osc.period_of(own_rate).max(2), periods, k_max, d.osc.harmonic1_gain)
}

/// The record's frequency correction for pasted lane `j` at its own rate: as
/// `Doc::reflag_computed` builds it (gated on the record, never on
/// the channel's kind; only the selected frequency channel itself is exempt).
pub(crate) fn pending_corr(d: &Doc, j: usize) -> Option<fvb_core::freqcorr::FreqCorr<'_>> {
    let rate = d.pending_of(j)?.pasted.rate;
    fvb_core::freqcorr::of(&d.osc).filter(|_| fvb_core::freqcorr::selected_extra(&d.osc) != Some(j)).map(|c| c.at_rate(rate))
}

/// A pasted analog lane's bins in the frequency diagram: its own samples at
/// the record's cursor index, its own rate's window, the record's correction.
pub(crate) fn pending_bins(d: &Doc, j: usize, pos: usize, periods: usize, k_max: usize) -> Vec<f64> {
    let (Some(p), Some(c)) = (d.pending_of(j), d.computed.get(j)) else { return vec![0.0; k_max + 1] };
    fvb_core::freqcorr::spectrum(pending_corr(d, j), &c.pending_own, pos, d.osc.period_of(p.pasted.rate).max(2), periods, k_max, d.osc.harmonic1_gain)
}

fn circle_range(d: &Doc, between: bool, (k1, k2): (usize, usize)) -> std::ops::RangeInclusive<usize> {
    let len = d.osc.sample_count();
    let n = d.osc.samples_per_cycle().max(1);
    let (a, b) = if between { (k1.min(k2), k1.max(k2)) } else { (n, len) };
    a.max(n).min(len)..=b.max(n).min(len)
}

/// A point of the circle diagram: a non-finite part or a sample past the
/// values gives the origin.
/// The differential scale's range:
/// N..=len, or with «Діапазон між візирами» [min(c1,c2), max(c1,c2)]
/// NOT raised to N — each bound only capped at the sample count — while
/// the curves keep the circle's range.
fn diff_scale_range(d: &Doc, between: bool, (k1, k2): (usize, usize)) -> std::ops::RangeInclusive<usize> {
    let len = d.osc.sample_count();
    if !between {
        return circle_range(d, false, (k1, k2));
    }
    let (a, b) = (k1.min(k2), k1.max(k2));
    a.min(len)..=b.min(len)
}

/// The largest |value| of the enabled differential pairs over `range`
/// (NaN skipped, 0 past the values).
fn diff_scale_max(sh: Shown, range: std::ops::RangeInclusive<usize>) -> f64 {
    let d = sh.d;
    let len = d.osc.sample_count();
    let mut m = 0.0f64;
    for p in sh.dif_pairs().iter().filter(|p| p.on) {
        if let (Some((dif, _)), Some((tor, _))) = (inst_by_name(d, &p.a), inst_by_name(d, &p.b)) {
            for k in range.clone().filter(|&k| k < len) {
                for v in [tor(k), dif(k)] {
                    if !v.is_nan() {
                        m = m.max(v.abs());
                    }
                }
            }
        }
    }
    m
}

fn finite_or_origin(p: [f64; 2]) -> [f64; 2] {
    if p[0].is_finite() && p[1].is_finite() {
        p
    } else {
        [0.0, 0.0]
    }
}

/// The loci of a plane as diagram `sh` shows the record.
fn plane_loci(sh: Shown, diff: bool, between: bool) -> Vec<Locus> {
    let d = sh.d;
    let mut out = Vec::new();
    let range = circle_range(d, between, sh.k);
    // The marks use the cursors as they are: past the values, the origin.
    let (k1, k2) = sh.k;
    let len = d.osc.sample_count();
    // 0 past the values or for NaN.
    let inst = |s: &dyn Fn(usize) -> f64, k: usize| if k < len { Some(s(k)).filter(|v| v.is_finite()).unwrap_or(0.0) } else { 0.0 };
    if diff {
        // (Iгальм, Iдиф) of every enabled pair, the same range
        // as the circle's, the Iдиф channel's colour, one scale.
        for p in sh.dif_pairs().iter().filter(|p| p.on) {
            if let (Some((dif, col)), Some((tor, _))) = (inst_by_name(d, &p.a), inst_by_name(d, &p.b)) {
                let f = |k| [inst(&tor, k), inst(&dif, k)];
                let pair_units = Some([shown_by_name(d, &p.a), shown_by_name(d, &p.b)]);
                // The table reads the raw values (a non-finite one empties
                // the cells).
                let raw = |k: usize| if k < len { [tor(k), dif(k)] } else { [0.0, 0.0] };
                out.push(Locus { name: p.legend_label(), unit: Default::default(), color: col, power: false, pts: range.clone().map(f).collect(), c1: raw(k1), c2: raw(k2), markers: true, pair_units });
            }
        }
        return out;
    }
    let mut push = |name: String, unit: fvb_core::units::Shown, color: Color32, power: bool, markers: bool, f: &dyn Fn(usize) -> [f64; 2]| {
        let g = |k| finite_or_origin(f(k));
        out.push(Locus { name, unit, color, power, pts: range.clone().map(g).collect(), c1: f(k1), c2: f(k2), markers, pair_units: None });
    };
    for (i, ch) in d.osc.analog.iter().enumerate() {
        if sh.analog(i) {
            // The phasor cache holds the values read through the shown factor.
            let ph = &d.analysis.phasors[i];
            // The scale by the canonical unit, "" in ADC mode (→ power).
            let canon = if d.chans[i].adc_counts { "" } else { ch.unit.trim() };
            let unit = fvb_core::units::Shown::file(canon, ch.per_second);
            push(ch.id.clone(), unit, d.chans[i].color, !dg::is_ohm(canon), true, &|k| ph.get(k).map_or([0.0, 0.0], |z| [z.re, z.im]));
        }
    }
    for (j, c) in d.computed.iter().enumerate().filter(|(j, _)| sh.computed(*j)) {
        let series = |k: usize| {
            if k >= len {
                return [0.0, 0.0];
            }
            let z = match &c.phasors {
                Some(p) => p.get(k).copied().unwrap_or_default(),
                None => fvb_core::freqcorr::phasor_at(d.computed_corr(j), fvb_core::freqcorr::OTHER, &c.samples, k, d.computed_period(j)),
            };
            [z.re, z.im]
        };
        // The canonical unit decides the scale, "" → power.
        let unit = c.canon_unit();
        let power = !dg::is_ohm(unit);
        push(c.name.clone(), fvb_core::units::Shown::computed(unit), c.color, power, true, &series);
    }
    // R/X pairs: instantaneous values (as the channel math reads them: 0 past
    // the values or NaN, per coordinate), the Ω scale, the R channel's unit, no marks.
    for p in sh.rx_pairs().iter().filter(|p| p.on) {
        if let (Some((r, col)), Some((x, _))) = (inst_by_name(d, &p.a), inst_by_name(d, &p.b)) {
            push(p.legend_label(), shown_by_name(d, &p.a), col, false, false, &|k| [inst(&r, k), inst(&x, k)]);
        }
    }
    out
}

/// A characteristic as painted: palette index and its regions.
struct CharDraw {
    pal: usize,
    op: Vec<Shape>,
    rs: Vec<Shape>,
    /// Its index in the block, and whether it has circles or ellipses (built again finer in a fitted view).
    ci: usize,
    curves: bool,
}

/// What a plane shows on its grid.
struct PlaneContent {
    draws: Vec<CharDraw>,
    loci: Vec<Locus>,
    /// The reset characteristics are painted too.
    show_reset: bool,
}

/// Paint one region: even-odd fill (alpha 50) clipped to the region, then
/// a 1 px frame (`FrameRgn`): the region's own edge pixels, solid (a
/// shallow edge 1–2 rows of the frame colour, not a thin line).
fn paint_region(p: &egui::Painter, rings: &[Vec<[f32; 2]>], fill: Option<Color32>, frame: Color32, clip: Rect) {
    // A vector page (#263): the fill as one even-odd polygon, the edge as closed 1 px lines through the vertices.
    if crate::scene::vector() {
        let rings: Vec<Vec<Pos2>> = rings.iter().map(|r| r.iter().map(|q| Pos2::new(q[0], q[1])).collect()).collect();
        if let Some(fill) = fill.filter(|_| rings.iter().any(|r| r.len() >= 3)) {
            p.add(crate::scene::Poly { rings: rings.clone(), even_odd: true, fill }.shape());
        }
        for r in rings.into_iter().filter(|r| r.len() >= 3) {
            p.add(egui::Shape::closed_line(r, Stroke::new(1.0f32, frame)));
        }
        return;
    }
    // The frame's pen: a square of whole pixels at the display scale (one pixel at 100 % and on paper). The spans are
    // worked in whole device pixels (`span_ppp`: off Windows at egui's fractional scale `d` of them a point, #383): the
    // rings and the clip scaled by `d`, the runs given back in points, every edge on a device pixel's edge.
    let d = span_ppp();
    let scaled: Vec<Vec<[f32; 2]>>;
    let (rings, clip) = if d == 1.0 {
        (rings, clip)
    } else {
        scaled = rings.iter().map(|r| r.iter().map(|q| [q[0] * d, q[1] * d]).collect()).collect();
        // The clip on whole device pixels too, so a region's outermost row is a whole pixel.
        (&scaled[..], Rect::from_min_max((clip.min * d).round(), (clip.max * d).round()))
    };
    let back = |r: Rect| if d == 1.0 { r } else { Rect::from_min_max(r.min / d, r.max / d) };
    let pen = span_pen();
    // The rows the spans are computed on reach past the clip by the pen and a row, so that the first and last rows' synthetic
    // edge (a region cut off by the rows' range, not by its own border) never lands inside the clip.
    let pad = pen.ceil() as i32 + 1;
    let (y0, y1) = (clip.top().floor() as i32 - pad, clip.bottom().ceil() as i32 + pad);
    // The same across: a span is cut that far past the clip, so a region far wider than the plot (a deep zoom, #424)
    // costs the plot's width per row, not its own; the cut's synthetic edge stays outside the clip.
    let (x0, x1) = (clip.left().floor() - pad as f32, clip.right().ceil() + pad as f32);
    let spans: Vec<(i32, f32, f32)> = dg::scanline_spans(rings, y0, y1).into_iter().filter_map(|(y, a, b)| (b.min(x1) > a.max(x0)).then_some((y, a.max(x0), b.min(x1)))).collect();
    if let Some(fc) = fill {
        let mut mesh = egui::Mesh::default();
        for (y, a, b) in dg::region_runs(&spans) {
            let r = Rect::from_min_max(Pos2::new(a as f32, y as f32), Pos2::new(b as f32, y as f32 + 1.0)).intersect(clip);
            if r.is_positive() {
                mesh.add_colored_rect(back(r), fc);
            }
        }
        p.add(egui::Shape::mesh(mesh));
    }
    let mut mesh = egui::Mesh::default();
    for (y, a, b) in dg::frame_runs(&spans) {
        let r = Rect::from_min_max(Pos2::new(a as f32, y as f32), Pos2::new(b as f32 + pen - 1.0, y as f32 + pen)).intersect(clip);
        if r.is_positive() {
            mesh.add_colored_rect(back(r), frame);
        }
    }
    p.add(egui::Shape::mesh(mesh));
}

/// How one of the plane's texts — an edge label or the scale's value — is written (diff-pan, 0.9.0).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EdgeFit {
    Full,
    /// The value alone, without the axis name and unit the first label already gives.
    Short,
    Hidden,
}

/// How a text fits among the texts already placed (`taken`): in full when its box lies within `across` (the grid's
/// left and right, half a point of slack) and keeps `gap` clear of all of them, else as its value alone when that does,
/// else not at all — so the plane's texts never overlap (a narrow plot with long values ran the two Ires labels into
/// each other) nor run out of the grid (a narrow circle plane's).
fn edge_fit(taken: &[Rect], across: (f32, f32), full: Rect, short: Rect, gap: f32) -> EdgeFit {
    let clear = |r: Rect| r.min.x >= across.0 - 0.5 && r.max.x <= across.1 + 0.5 && taken.iter().all(|t| !t.expand(gap).intersects(r));
    if clear(full) {
        EdgeFit::Full
    } else if clear(short) {
        EdgeFit::Short
    } else {
        EdgeFit::Hidden
    }
}

/// One of a plane's texts where it is painted.
#[derive(Debug, Clone, PartialEq)]
struct PlacedText {
    text: String,
    at: Pos2,
    align: egui::Align2,
}

/// A plane's texts beside its grid ([`plane_edge_labels`]).
#[derive(Debug, Clone, PartialEq)]
struct PlaneLabels {
    /// The coordinate at each frame edge, in the order they are painted: right, left, top, bottom; the hidden ones left
    /// out.
    edges: Vec<PlacedText>,
    /// The scale box, one cell of the grid, and the value of a cell beside it (none when it does not fit).
    cell_box: Rect,
    scale: Option<PlacedText>,
}

impl PlaneFrame {
    /// A number of the plane at a scale of `step` units a cell: a view a zoom rectangle left has a scale that need not
    /// be round, and its numbers are written to the scale's own precision ([`fit_num`]), the round views' as `%g` (#424).
    fn number(&self, v: f64, step: f64) -> String {
        if self.fitted { fit_num(v, step) } else { fvb_core::views::fmt_g(v) }
    }

    /// A circle plane's edge label in full and short, `"%s: %g %s%s, %g %s%s"` of `a` on the Ω scale and `b` on the
    /// power one: the Ω value goes out with the unit «Ω», which is never prefixed; the power one with `unit`; the
    /// unit texts are "Ohm" / "W" / "var" as shown.
    fn power_label(&self, axis: &str, a: f64, b: f64, unit: &str) -> (String, String) {
        // C's `%g` keeps a zero's sign: with no loci (scale 0) the left
        // edge, −(n·u) − ox·u, is −0 («R: -0 Ом, -0 Вт» on the left,
        // «0» on the other three edges).
        let signed = |v: f64, step: f64| if !self.fitted && v == 0.0 && v.is_sign_negative() { "-0".to_string() } else { self.number(v, step) };
        let upc = self.sc.upc;
        let (sb, pb) = fvb_core::views::si(b);
        let step = if b != 0.0 { upc[1] * sb / b } else { upc[1] };
        let pb = fvb_core::views::prefix_text(pb, &crate::i18n::tr);
        let full = format!(" {axis}: {} {}, {} {pb}{}", signed(a, upc[0]), fvb_core::units::localise("Ohm", &crate::i18n::tr), signed(sb, step), fvb_core::units::localise(unit, &crate::i18n::tr));
        // Short: the values alone; the power one keeps its prefixed unit (the prefix can differ between the edges).
        (full, format!(" {}, {} {pb}{}", signed(a, upc[0]), signed(sb, step), fvb_core::units::localise(unit, &crate::i18n::tr)))
    }

    /// A differential plane's edge label in full and short: `diag-axis-value` with `axis`, the unit «ном», never
    /// prefixed.
    fn nominal_label(&self, axis: &str, v: f64) -> (String, String) {
        let value = self.number(v, self.sc.upc[0]);
        let full = tr_args("diag-axis-value", &[("axis", tr(axis).into()), ("value", value.clone().into()), ("unit", fvb_core::units::localise("nom", &crate::i18n::tr).into())]);
        (full, format!(" {value}"))
    }

    /// The four edge labels (the coordinate at each frame edge, pan included) in full and short: right, left, top,
    /// bottom.
    fn edge_texts(&self, diff: bool) -> [(String, String); 4] {
        let (oc, upc) = (self.oc, self.sc.upc);
        let (nx, ny) = (f64::from(self.sc.half_cells.0), f64::from(self.sc.half_cells.1));
        if diff {
            // `diag-axis-restraint` (left / right) and `diag-axis-diff` (top / bottom).
            let x = |sign: f64| self.nominal_label("diag-axis-restraint", (sign * nx - oc[0]) * upc[0]);
            let y = |sign: f64| self.nominal_label("diag-axis-diff", (oc[1] + sign * ny) * upc[0]);
            [x(1.0), x(-1.0), y(1.0), y(-1.0)]
        } else {
            // In this order of operations:
            // ±(n·u) − ox·u across, oy·u ± n·u up and down.
            let edge = |s: usize, sign: f64| sign * (nx * upc[s]) - oc[0] * upc[s];
            let edge_y = |s: usize, sign: f64| oc[1] * upc[s] + sign * (ny * upc[s]);
            let x = |sign: f64| self.power_label("R", edge(0, sign), edge(1, sign), "W");
            let y = |sign: f64| self.power_label("X", edge_y(0, sign), edge_y(1, sign), "var");
            [x(1.0), x(-1.0), y(1.0), y(-1.0)]
        }
    }

    /// The value of a cell, `" %g %s%s, %g %s%s"` (Ω never prefixed); the differential plane's
    /// `" %g %S%s"` with «ном».
    fn cell_text(&self, diff: bool) -> String {
        let upc = self.sc.upc;
        let ohm = self.number(upc[0], upc[0]);
        if diff {
            return tr_args("diag-axis-value-bare", &[("value", ohm.into()), ("unit", fvb_core::units::localise("nom", &crate::i18n::tr).into())]);
        }
        let (v, pb) = fvb_core::views::si(upc[1]);
        let pb = fvb_core::views::prefix_text(pb, &crate::i18n::tr);
        format!(" {ohm} {}, {} {pb}{}", fvb_core::units::localise("Ohm", &crate::i18n::tr), self.number(v, v), fvb_core::units::localise("W", &crate::i18n::tr))
    }
}

/// Where the texts beside the grid of the plane `f` go, `size_of` measuring a text; nothing is painted here.
///
/// The plane's texts never overlap and stay inside the grid across (diff-pan): in turn the scale's value, the
/// left, the top, the right and the bottom label is written in full, as its value alone (an edge label without
/// its axis name and unit; the scale's value has no short form), or not at all, whichever first stays within
/// the grid's width and keeps clear of the texts placed before it ([`edge_fit`]).
/// The top and bottom labels start right of the centre line; one too long for the room there moves left so
/// that it ends inside the frame (a narrow plot cut it at the scroll bar), but no further than the frame's left.
fn plane_edge_labels(f: &PlaneFrame, diff: bool, size_of: impl Fn(&str) -> Vec2) -> PlaneLabels {
    use egui::Align2;
    let (frame, c, cell, gap) = (f.frame, f.c, f.sc.cell_pt, ds(3.0));
    let texts = f.edge_texts(diff);
    let anchors = [
        (Pos2::new(frame.right() - gap, c.y - gap), Align2::RIGHT_BOTTOM),
        (Pos2::new(frame.left() + gap, c.y - gap), Align2::LEFT_BOTTOM),
        (Pos2::new(c.x + gap, frame.top() + gap), Align2::LEFT_TOP),
        (Pos2::new(c.x + gap, frame.bottom() - gap), Align2::LEFT_BOTTOM),
    ];
    let place = |k: usize, text: &str| {
        let ((at, align), size) = (anchors[k], size_of(text));
        let at = if k < 2 { at } else { Pos2::new(at.x.min(frame.right() - gap - size.x).max(frame.left() + gap), at.y) };
        (PlacedText { text: text.to_string(), at, align }, align.anchor_size(at, size))
    };
    let across = (frame.left(), frame.right());
    let cell_box = Rect::from_min_size(Pos2::new(frame.left() + cell, frame.bottom() - 2.0 * cell), Vec2::splat(cell));
    let scale = PlacedText { text: f.cell_text(diff), at: Pos2::new(cell_box.right() + gap, cell_box.center().y), align: Align2::LEFT_CENTER };
    let scale_box = scale.align.anchor_size(scale.at, size_of(&scale.text));
    let scale = (edge_fit(&[], across, scale_box, scale_box, gap) == EdgeFit::Full).then_some(scale);
    let mut taken: Vec<Rect> = scale.iter().map(|_| scale_box).collect();
    let mut edges = [None, None, None, None];
    for k in [1, 2, 0, 3] {
        let (full, short) = (place(k, &texts[k].0), place(k, &texts[k].1));
        let fitting = match edge_fit(&taken, across, full.1, short.1, gap) {
            EdgeFit::Full => full,
            EdgeFit::Short => short,
            EdgeFit::Hidden => continue,
        };
        taken.push(fitting.1);
        edges[k] = Some(fitting.0);
    }
    PlaneLabels { edges: edges.into_iter().flatten().collect(), cell_box, scale }
}

/// Paints a plane's texts beside its grid: the right, left, top and bottom edge label, then the scale box and its value.
fn paint_plane_labels(p: &egui::Painter, f: &PlaneFrame, diff: bool) {
    let labels = plane_edge_labels(f, diff, |t| p.layout_no_wrap(t.to_string(), font(), TEXT).size());
    // The DC keeps its default OPAQUE mode here: each text cell is
    // painted white first, hiding the grid under it.
    let opaque = |t: &PlacedText| {
        let gal = p.layout_no_wrap(t.text.clone(), font(), TEXT);
        let r = t.align.anchor_size(t.at, gal.size());
        p.rect_filled(r, 0.0, Color32::WHITE);
        p.galley(r.min, gal, TEXT);
    };
    labels.edges.iter().for_each(opaque);
    // One cell filled (240,240,240), outlined with the axes pen — black ⌊2s/3⌋ on paper.
    p.rect(labels.cell_box, 0.0, Color32::from_gray(240), f.axes_pen);
    labels.scale.iter().for_each(opaque);
}

/// Paints a plane's grid, its frame and its axes.
fn paint_plane_grid(p: &egui::Painter, f: &PlaneFrame) {
    let PlaneFrame { c, origin, frame, .. } = *f;
    let cell = f.sc.cell_pt;
    let (nx, ny) = f.sc.half_cells;
    // Grid: lines every cell outward from the centre, the
    // frame at a whole number of cells, axes through the origin.
    for k in 0..ny {
        for y in [c.y + k as f32 * cell, c.y - k as f32 * cell] {
            p.px_segment([Pos2::new(frame.left(), y), Pos2::new(frame.right(), y)], f.grid_pen);
        }
    }
    for k in 0..nx {
        for x in [c.x + k as f32 * cell, c.x - k as f32 * cell] {
            p.px_segment([Pos2::new(x, frame.top()), Pos2::new(x, frame.bottom())], f.grid_pen);
        }
    }
    // The frame as four aligned 1 px lines (a stroked rect straddles
    // its outline and blurs over two pixels; this gives one crisp row). GDI's
    // Rectangle leaves out its right and bottom
    // edges: those lines are a device pixel in.
    let (fr, fb) = (frame.right() - dpx(1.0), frame.bottom() - dpx(1.0));
    p.px_hline(frame.left()..=fr, frame.top(), f.frame_pen);
    p.px_hline(frame.left()..=fr, fb, f.frame_pen);
    p.px_vline(frame.left(), frame.top()..=fb, f.frame_pen);
    p.px_vline(fr, frame.top()..=fb, f.frame_pen);
    if (f.rect.left()..=f.rect.right()).contains(&origin.x) {
        p.px_segment([Pos2::new(origin.x, frame.top()), Pos2::new(origin.x, frame.bottom())], f.axes_pen);
    }
    if (f.rect.top()..=f.rect.bottom()).contains(&origin.y) {
        p.px_segment([Pos2::new(frame.left(), origin.y), Pos2::new(frame.right(), origin.y)], f.axes_pen);
    }
}

/// Paints a plane's loci over its plot (`p` clipped to it).
fn paint_plane_loci(p: &egui::Painter, f: &PlaneFrame, loci: &[Locus], diff: bool) {
    let to_px = |x: f64, y: f64, ppu: f64| [f.origin.x + (x * ppu) as f32, f.origin.y - (y * ppu) as f32];
    // Loci: the channels' polylines, then their "+" at
    // cursor 1 (200, 0, 0) and cursor 2 (0, 0, 200), then the R/X
    // pairs' polylines.
    // (The same for the differential plane.)
    let (red, blue) = (Color32::from_rgb(200, 0, 0), Color32::from_rgb(0, 0, 200));
    let ordered = loci.iter().filter(|l| l.markers).map(|l| (l, false)).chain(loci.iter().filter(|l| l.markers).map(|l| (l, true))).chain(loci.iter().filter(|l| !l.markers).map(|l| (l, false)));
    for (l, marks) in ordered {
        let Some(ppu) = f.sc.ppu[usize::from(l.power && !diff)] else { continue };
        let mut run: Vec<Pos2> = Vec::new();
        let flush = |run: &mut Vec<Pos2>| {
            if run.len() >= 2 {
                p.add(egui::Shape::line(std::mem::take(run), stroke(dline(1.0), l.color)));
            }
            run.clear();
        };
        if !marks {
            for v in &l.pts {
                if v[0].is_finite() && v[1].is_finite() {
                    let q = to_px(v[0], v[1], ppu);
                    run.push(Pos2::new(q[0], q[1]));
                } else {
                    flush(&mut run);
                }
            }
            flush(&mut run);
            continue;
        }
        for (v, col) in [(l.c1, red), (l.c2, blue)] {
            if v[0].is_finite() && v[1].is_finite() {
                let q = to_px(v[0], v[1], ppu);
                let q = Pos2::new(q[0], q[1]);
                // Arms ±4·s; the pens are function-static (made at the
                // first, screen, call), so a print keeps them 1 px.
                let w = dpx(1.0);
                let arm = ds(4.0);
                p.line_segment([q - Vec2::new(arm, 0.0), q + Vec2::new(arm, 0.0)], stroke(w, col));
                p.line_segment([q - Vec2::new(0.0, arm), q + Vec2::new(0.0, arm)], stroke(w, col));
            }
        }
    }
}

/// Whites out what a printed plane paints past its frame.
fn crop_printed_plane(p: &egui::Painter, f: &PlaneFrame) {
    // Real print only: four white
    // FillSolidRect(x, y, width, height) measured from the PAGE origin
    // around the frame inflated by ⌊2s/3⌋ + 1 — (0, 0, R, T),
    // (0, 0, L, B), (R, 0, L, B), (0, B, L + R, T) in page terms — crop
    // what overflows it, oddly sized.
    if let (Some(s), Some(o)) = (print_s(), PRINT_PAGE.with(std::cell::Cell::get)) {
        let edge = f.frame.expand(((2.0 * s / 3.0).floor() + 1.0) / s);
        let (l, t, r, b) = (edge.left() + o.x, edge.top() + o.y, edge.right() + o.x, edge.bottom() + o.y);
        for (x, y, w, h) in [(0.0, 0.0, r, t), (0.0, 0.0, l, b), (r, 0.0, l, b), (0.0, b, l + r, t)] {
            p.rect_filled(Rect::from_min_size(Pos2::new(x - o.x, y - o.y), Vec2::new(w, h)), 0.0, Color32::WHITE);
        }
    }
}

/// The area the plot's shapes may cover: the pixels inside the frame's four lines as they are really drawn. The pen
/// is `pen` wide (the one in use: 1 device pixel to 2 on screen at 165 %, ⌊2s/3⌋ on paper) and `px_snap`ped as the lines
/// are; the right and bottom lines lie `edge` (one device pixel) in, as GDI's Rectangle leaves its edges out. Within the client.
fn plot_clip(frame: Rect, client: Rect, pen: f32, ppp: f32, edge: f32) -> Rect {
    let snap = |v: f32| crate::oscgeom::px_snap(ppp, v, pen);
    let half = pen / 2.0;
    let min = Pos2::new(snap(frame.left()) + half, snap(frame.top()) + half);
    let max = Pos2::new(snap(frame.right() - edge) - half, snap(frame.bottom() - edge) - half);
    Rect::from_min_max(min, max).intersect(client)
}

fn dotted(p: &egui::Painter, a: Pos2, b: Pos2, color: Color32, width: f32) {
    p.extend(egui::Shape::dashed_line(&[a, b], stroke(width, color), 2.0, 2.0));
}

/// GDI's cosmetic PS_DOT over whole pixels (3 on, 3 off, from the
/// figure's first pixel): pixel (x, y) is the square from (x, y).
fn gdi_dots(p: &egui::Painter, px: &[(i32, i32)], color: Color32) {
    gdi_pixels(p, px, color, true);
}

/// A vector page's GDI_dots along the pixels from `a` towards `b` (`line_pixels`, `b` left out): a dash of three
/// pixels, a gap of three, from the first pixel's near edge.
fn dots_line(p: &egui::Painter, a: (i32, i32), b: (i32, i32), color: Color32) {
    let (a, b) = (Pos2::new(a.0 as f32, a.1 as f32), Pos2::new(b.0 as f32, b.1 as f32));
    let d = b - a;
    if d.length() == 0.0 {
        return;
    }
    // PS_DOT counts pixels along the major axis: a dash is three of them, so `e` (the length of one step) long each.
    let major = d.x.abs().max(d.y.abs());
    let e = d.length() / major;
    let half = Vec2::splat(0.5) - d / major * 0.5;
    p.extend(egui::Shape::dashed_line(&[a + half, b + half], Stroke::new(1.0f32, color), 3.0 * e, 3.0 * e));
}

/// A vector page's circle of `circle_pixels` (about pixel `c`, radius `r` as its box): a 1 px circle through the
/// pixels' centres, solid or dotted (3 on, 3 off along it).
fn circle_line(p: &egui::Painter, c: (i32, i32), r: i32, color: Color32, dots: bool) {
    let (centre, rr) = (Pos2::new(c.0 as f32, c.1 as f32), r as f32 - 0.5);
    if rr <= 0.0 {
        return;
    }
    if !dots {
        // egui strokes a circle outside its radius: the 1 px ring lies from `r - 1` to `r` about the centre, as the
        // pixels of `circle_pixels` do.
        p.circle_stroke(centre, rr - 0.5, Stroke::new(1.0f32, color));
        return;
    }
    let n = ((std::f32::consts::TAU * rr / 2.0).ceil() as i32).max(24);
    let pts: Vec<Pos2> = (0..=n).map(|i| {
        let t = i as f32 / n as f32 * std::f32::consts::TAU;
        centre + Vec2::new(rr * t.cos(), -rr * t.sin())
    }).collect();
    p.extend(egui::Shape::dashed_line(&pts, Stroke::new(1.0f32, color), 3.0, 3.0));
}

/// `px` lit in `color`: every one, or PS_DOT's three of each six. The pixels are the span painters' own ([`span_px`]):
/// device pixels off Windows at egui's fractional scale (#383), given back in points.
fn gdi_pixels(p: &egui::Painter, px: &[(i32, i32)], color: Color32, dots: bool) {
    // At the display scale the pen is `w` pixels (a square, centred as far as whole pixels allow) and the dash `w`
    // times as long (the pattern is of the pen's width).
    let (d, w) = (span_ppp(), span_pen() as usize);
    let off = ((w - 1) / 2) as f32;
    let mut mesh = egui::Mesh::default();
    for (k, &(x, y)) in px.iter().enumerate() {
        if !dots || k % (6 * w) < 3 * w {
            let r = Rect::from_min_size(Pos2::new(x as f32 - off, y as f32 - off), Vec2::splat(w as f32));
            mesh.add_colored_rect(if d == 1.0 { r } else { Rect::from_min_max(r.min / d, r.max / d) }, color);
        }
    }
    p.add(egui::Shape::mesh(mesh));
}

/// The pixels LineTo lights from `a` towards `b` (Bresenham, `b` left out).
fn line_pixels(a: (i32, i32), b: (i32, i32)) -> Vec<(i32, i32)> {
    let (dx, dy) = ((b.0 - a.0).abs(), -(b.1 - a.1).abs());
    let (sx, sy) = ((b.0 - a.0).signum(), (b.1 - a.1).signum());
    let (mut x, mut y, mut err) = (a.0, a.1, dx + dy);
    let mut out = Vec::new();
    while (x, y) != b {
        out.push((x, y));
        let e2 = 2 * err;
        if e2 >= dy {
            err += dy;
            x += sx;
        }
        if e2 <= dx {
            err += dx;
            y += sy;
        }
    }
    out
}

/// Ellipse's pixels for a circle of radius `r` about pixel `c` (its box
/// from c − r to c + r, the right and bottom edges out), counter-clockwise
/// from the right.
fn circle_pixels(c: (i32, i32), r: i32) -> Vec<(i32, i32)> {
    let n = (8 * r).max(8);
    let (cx, cy, rr) = (c.0 as f32 - 0.5, c.1 as f32 - 0.5, r as f32 - 0.5);
    let mut out: Vec<(i32, i32)> = Vec::new();
    for i in 0..n {
        let t = i as f32 / n as f32 * std::f32::consts::TAU;
        let q = ((cx + rr * t.cos()).round() as i32, (cy - rr * t.sin()).round() as i32);
        if out.last() != Some(&q) && out.first() != Some(&q) {
            out.push(q);
        }
    }
    out
}

/// A tool button glyph of the pane toolbars (our own line art).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Tool {
    Channels,
    Range,
    Reset,
    ReIm,
    Polar,
    Values,
    Reload,
    Plus,
    Minus,
    Up,
    Down,
    Left,
    Right,
}

fn paint_tool(p: &egui::Painter, r: Rect, t: Tool, c: Color32) {
    let r = r.shrink(4.0);
    let s = stroke(1.4, c);
    let pt = |x: f32, y: f32| Pos2::new(r.left() + x * r.width(), r.top() + y * r.height());
    let tri = |a: Pos2, b: Pos2, d: Pos2| egui::Shape::convex_polygon(vec![a, b, d], c, Stroke::NONE);
    match t {
        Tool::Channels => {
            for y in [0.2, 0.5, 0.8] {
                p.circle_filled(pt(0.12, y), 1.6, c);
                p.line_segment([pt(0.3, y), pt(1.0, y)], s);
            }
        }
        Tool::Range => {
            p.line_segment([pt(0.1, 0.0), pt(0.1, 1.0)], s);
            p.line_segment([pt(0.9, 0.0), pt(0.9, 1.0)], s);
            p.line_segment([pt(0.2, 0.5), pt(0.8, 0.5)], s);
            p.add(tri(pt(0.2, 0.5), pt(0.38, 0.35), pt(0.38, 0.65)));
            p.add(tri(pt(0.8, 0.5), pt(0.62, 0.35), pt(0.62, 0.65)));
        }
        Tool::Reset => {
            let q = Rect::from_min_max(pt(0.05, 0.05), pt(0.95, 0.95));
            for (a, b) in [(q.left_top(), q.right_top()), (q.right_top(), q.right_bottom()), (q.right_bottom(), q.left_bottom()), (q.left_bottom(), q.left_top())] {
                dotted(p, a, b, c, 1.4);
            }
        }
        Tool::ReIm | Tool::Values => {
            let txt = if t == Tool::ReIm { "Re" } else { "12" };
            p.text(r.center(), egui::Align2::CENTER_CENTER, txt, FontId::proportional(r.height() * 0.85), c);
        }
        Tool::Polar => {
            p.circle_stroke(r.center(), r.width() * 0.45, s);
            p.line_segment([r.center(), pt(0.85, 0.2)], s);
        }
        Tool::Reload => {
            p.add(egui::Shape::line((0..=10).map(|k| {
                let a = 0.6 + k as f32 / 10.0 * 4.6;
                r.center() + Vec2::new(a.cos(), -a.sin()) * r.width() * 0.42
            }).collect(), s));
            p.add(tri(pt(0.85, 0.05), pt(1.0, 0.45), pt(0.6, 0.35)));
        }
        Tool::Plus | Tool::Minus => {
            p.line_segment([pt(0.1, 0.5), pt(0.9, 0.5)], stroke(2.0, c));
            if t == Tool::Plus {
                p.line_segment([pt(0.5, 0.1), pt(0.5, 0.9)], stroke(2.0, c));
            }
        }
        Tool::Up => {
            p.add(tri(pt(0.5, 0.1), pt(0.1, 0.8), pt(0.9, 0.8)));
        }
        Tool::Down => {
            p.add(tri(pt(0.5, 0.9), pt(0.1, 0.2), pt(0.9, 0.2)));
        }
        Tool::Left => {
            p.add(tri(pt(0.1, 0.5), pt(0.8, 0.1), pt(0.8, 0.9)));
        }
        Tool::Right => {
            p.add(tri(pt(0.9, 0.5), pt(0.2, 0.1), pt(0.2, 0.9)));
        }
    }
}

/// One toolbar button: (glyph, its command's prompt «description\ntitle»
/// — the tooltip's, `tips` —, command, checked state).
type ToolButton = (Tool, String, DiagCmd, Option<bool>);

/// A toolbar prompt: the description, a line break, the title (the same text twice when one key serves both).
fn tip2(desc: &str, title: &str) -> String {
    format!("{}\n{}", tr(desc), tr(title))
}

impl App {
    /// A plane's (between cursors, reset shown, readout) options.
    fn plane_opts(&self, pane: PaneId) -> (bool, bool, u8) {
        let o = self.opts(pane);
        if pane.kind == Pane::Differential {
            (o.diff_between, o.diff_show_reset, u8::from(o.diff_values))
        } else {
            (o.circle_between_cursors, o.circle_show_reset, o.circle_readout)
        }
    }

    fn plane_view(&mut self, pane: PaneId) -> &mut PlaneView {
        &mut self.insts[pane].view
    }

    /// The buttons of the toolbar of `pane`, top to bottom; `None` marks a separator.
    fn toolbar_buttons(&self, pane: PaneId) -> Vec<Option<ToolButton>> {
        match Window::of(pane.kind) {
            Window::Circle | Window::Diff => self.plane_buttons(pane),
            Window::Vector | Window::Freq => Vec::new(),
        }
    }

    /// The circle or the differential diagram's buttons.
    fn plane_buttons(&self, pane: PaneId) -> Vec<Option<ToolButton>> {
        let (between, reset, readout) = self.plane_opts(pane);
        let mut v = vec![
            // Channels, range, reset, readout, reload, zoom, pan.
            Some((Tool::Channels, tip2("dtool-channels", "diag-channels"), DiagCmd::ChannelsMenu, None)),
            None,
            Some((Tool::Range, tip2("diag-between", "diag-between"), DiagCmd::BetweenCursors, Some(between))),
            Some((Tool::Reset, tip2("dtool-reset", "dtool-reset-short"), DiagCmd::ShowReset, Some(reset))),
            None,
        ];
        if pane.kind == Pane::Differential {
            v.push(Some((Tool::Values, tr("diag-show-values"), DiagCmd::Readout(1), Some(readout != 0))));
        } else {
            v.push(Some((Tool::ReIm, tip2("diag-show-reim", "diag-show-reim"), DiagCmd::Readout(1), Some(readout == 1))));
            v.push(Some((Tool::Polar, tip2("diag-show-polar", "diag-show-polar"), DiagCmd::Readout(2), Some(readout == 2))));
        }
        v.extend([
            None,
            Some((Tool::Reload, tip2("diag-reload", "diag-reload"), DiagCmd::Reload, None)),
            None,
            Some((Tool::Plus, tip2("dtool-zoom-in", "dtool-zoom-in"), DiagCmd::Zoom(true), None)),
            Some((Tool::Minus, tip2("dtool-zoom-out", "dtool-zoom-out"), DiagCmd::Zoom(false), None)),
            None,
            Some((Tool::Up, tip2("dtool-up", "dtool-up"), DiagCmd::Pan(false, -2), None)),
            Some((Tool::Down, tip2("dtool-down", "dtool-down"), DiagCmd::Pan(false, 2), None)),
            None,
            Some((Tool::Left, tip2("dtool-left", "dtool-left"), DiagCmd::Pan(true, -2), None)),
            Some((Tool::Right, tip2("dtool-right", "dtool-right"), DiagCmd::Pan(true, 2), None)),
        ]);
        v
    }

    /// The pane's vertical toolbar on its right edge, 16×16
    /// buttons. Call before the window's contents.
    pub fn pane_toolbar(&mut self, ui: &mut egui::Ui, pane: PaneId) {
        let buttons = self.toolbar_buttons(pane);
        let mut fire = None;
        // A 24 px strip, flat `window`.
        // At > 100 % its images stretched (`dpi::img`), the buttons and the
        // strip with them (150 %: 30 px buttons).
        let side = crate::dpi::img(16.0) + 6.0;
        let bar = egui::SidePanel::right(egui::Id::new(("pane_toolbar", self.insts[pane].uid))).resizable(false).show_separator_line(false).frame(egui::Frame::none()).exact_width(side + 2.0).show_inside(ui, |ui| {
            let r = ui.max_rect();
            ui.painter().rect_filled(r, 0.0, crate::theme::WINDOW);
            // The vertical toolbar's layout: 22 px buttons touching,
            // 8 px separators — a `line` row 3 px down with a white one under it, 14 px long from 6 px in.
            ui.add_space(1.0);
            ui.spacing_mut().item_spacing.y = 0.0;
            // Buttons that do not fit are cut off (a short toolbar), never
            // grow the pane past its slot.
            for b in &buttons {
                if ui.available_height() < side {
                    break;
                }
                let Some((tool, tip, cmd, checked)) = b else {
                    use crate::oscgeom::PixelLines;
                    let (sep, _) = ui.allocate_exact_size(Vec2::new(side + 2.0, 8.0), egui::Sense::hover());
                    let x = sep.left() + 6.0..=sep.left() + side - 3.0;
                    ui.painter().px_hline(x.clone(), sep.top() + 3.0, stroke(1.0, crate::theme::LINE));
                    ui.painter().px_hline(x, sep.top() + 4.0, stroke(1.0, Color32::WHITE));
                    continue;
                };
                let (rect, resp) = ui.allocate_exact_size(Vec2::splat(side), egui::Sense::click());
                // Checked: the toolbar's checked face.
                if checked == &Some(true) {
                    crate::ribbon::toolbar_checked(ui.painter(), rect, &crate::theme::palette());
                } else if resp.hovered() {
                    // The ribbon's hot face (the gold gradient).
                    crate::ribbon::hot_small(ui.painter(), rect, &crate::theme::palette());
                }
                let col = ui.visuals().text_color();
                paint_tool(ui.painter(), rect, *tool, col);
                // A prompt without «\n» is both title and description.
                let (desc, title) = tip.split_once('\n').unwrap_or((tip.as_str(), tip.as_str()));
                crate::tips::pointer_tip(ui, &resp, crate::tips::TipImage::Tool(&|p, r, c| paint_tool(p, r, *tool, c)), title, desc, false);
                if resp.clicked() {
                    fire = Some(cmd.clone());
                }
            }
        });
        self.insts[pane].toolbar = Some(bar.response.rect);
        if let Some(c) = fire {
            let at = ui.ctx().pointer_latest_pos().unwrap_or_default();
            let serial = self.diag.serial;
            self.diag_cmd(pane, c, at);
            if self.diag.serial != serial {
                if popmenu::click_ends_pass(ui.ctx()) {
                    self.diag_menu_opened_in(ui.ctx().cumulative_pass_nr());
                } else {
                    self.diag.menu = None;
                }
            }
        }
    }

    pub(crate) fn open_diag_menu(&mut self, pane: PaneId, kind: MenuKind, pos: Pos2) {
        self.diag.serial += 1;
        self.diag.menu = Some(OpenMenu { pane, kind, pm: PopMenu::new(self.diag.serial, pos), button: None });
    }

    fn menu_chans(&self, pane: PaneId) -> Vec<MenuChan> {
        let w = Window::of(pane.kind);
        let Some(sh) = self.shown(pane) else { return Vec::new() };
        let d = sh.d;
        doc_chans(d)
            .iter()
            .enumerate()
            // The circle's list skips pending (bit 14) channels.
            .filter(|(_, c)| if w == Window::Circle { !c.computed.is_some_and(|j| d.computed[j].formula == crate::merge_ui::PENDING) } else { listed(w, c) })
            .map(|(idx, c)| MenuChan { idx, name: c.name.clone(), unit: c.unit.clone(), on: shown_flag(&sh, c) })
            .collect()
    }

    /// The «Канали» submenu of diagram `pane`.
    fn channels_entries(&self, pane: PaneId) -> Vec<Entry<DiagCmd>> {
        let sh = self.shown(pane);
        match Window::of(pane.kind) {
            Window::Circle => {
                let pairs = sh.map(|s| s.rx_pairs().to_vec()).unwrap_or_default();
                let n = sh.map_or(0, |s| s.d.chans.len() + s.d.computed.len());
                dg::circle_channels_menu(sh.is_some(), &self.menu_chans(pane), n, &pairs)
            }
            Window::Diff => dg::diff_channels_menu(sh.is_some(), &sh.map(|s| s.dif_pairs().to_vec()).unwrap_or_default()),
            _ => dg::simple_channels_menu(&self.menu_chans(pane)),
        }
    }

    /// The «Візири» submenu of diagram `pane`'s context menu (#156, decision 16): the record's visors (the default),
    /// then each visor the record shows (vector, frequency) or each pair of them (circle, differential), the
    /// current choice radio-marked. A fixed choice the record lacks stays listed so the mark shows (the diagram
    /// reads the record's visors meanwhile).
    pub(crate) fn visor_entries(&self, pane: PaneId) -> Vec<Entry<DiagCmd>> {
        let cur = self.insts[pane].visor;
        let mut v = vec![Entry::item(tr("diag-visors-record"), true, Mark::Radio(cur == VisorChoice::Follow), DiagCmd::Visor(VisorChoice::Follow))];
        let fixed = self.visor_choices(pane);
        if !fixed.is_empty() {
            v.push(Entry::Sep);
            v.extend(fixed.into_iter().map(|(l, c)| Entry::item(l, true, Mark::Radio(c == cur), DiagCmd::Visor(c))));
        }
        v
    }

    /// The fixed visors (or pairs, for a plane) diagram `pane` can read: those the record shows, and the current choice.
    fn visor_choices(&self, pane: PaneId) -> Vec<(String, VisorChoice)> {
        let cur = self.insts[pane].visor;
        let exists = |k: u8| self.active_doc().is_some_and(|d| d.v_shown[usize::from(k)]);
        let name = |k: u8| tr(["visor-v1", "visor-v2", "visor-v3"][usize::from(k)]);
        let pairs = matches!(Window::of(pane.kind), Window::Circle | Window::Diff);
        let choices: Vec<(String, VisorChoice)> = if pairs {
            (0u8..3).flat_map(|a| (a + 1..3).map(move |b| (a, b))).map(|(a, b)| (format!("{} / {}", name(a), name(b)), VisorChoice::Pair(a, b))).collect()
        } else {
            (0u8..3).map(|k| (name(k), VisorChoice::One(k))).collect()
        };
        let shown = |c: VisorChoice| match c {
            VisorChoice::One(k) => exists(k),
            VisorChoice::Pair(a, b) => exists(a) && exists(b),
            VisorChoice::Follow => true,
        };
        choices.into_iter().filter(|(_, c)| shown(*c) || *c == cur).collect()
    }

    /// The «Візир» list of diagram `pane` in the new style: the record's visors, then [`App::visor_choices`].
    pub(crate) fn visor_list(&self, pane: PaneId) -> crate::diagwin::droplist::List<DiagCmd> {
        use crate::diagwin::{droplist::{List, Mark, Row}, Sample};
        let cur = self.insts[pane].visor;
        let color = |k: u8| Some(crate::theme::VISOR[usize::from(k.min(2))]);
        let sample = |c: VisorChoice| match c {
            VisorChoice::Follow => Sample::None,
            VisorChoice::One(k) => Sample::Visors([color(k), None]),
            VisorChoice::Pair(a, b) => Sample::Visors([color(a), color(b)]),
        };
        let row = |(text, c): (String, VisorChoice)| Row::words(text, Mark::Radio(c == cur), sample(c), DiagCmd::Visor(c));
        List { fixed: vec![row((tr("diag-visors-record"), VisorChoice::Follow))], rows: self.visor_choices(pane).into_iter().map(row).collect(), stay: false }
    }

    /// The channels the «Канали» list of `pane` has: the ones its type lists, and any other it shows (dropped on it).
    pub(crate) fn diag_chans(&self, pane: PaneId) -> Vec<DiagChan> {
        let w = Window::of(pane.kind);
        let Some(sh) = self.shown(pane) else { return Vec::new() };
        doc_chans(sh.d)
            .into_iter()
            .enumerate()
            .map(|(idx, c)| (listed(w, &c), DiagChan { idx, on: shown_flag(&sh, &c), current: c.unit == "A", name: c.name, color: c.color }))
            .filter(|(listed, c)| *listed || c.on)
            .map(|(_, c)| c)
            .collect()
    }

    /// The «Канали» list of diagram `pane`: all, none, and a tick per channel with the `sample` of its line.
    pub(crate) fn channel_list(&self, pane: PaneId, sample: impl Fn(&DiagChan) -> crate::diagwin::Sample) -> crate::diagwin::droplist::List<DiagCmd> {
        use crate::diagwin::droplist::{List, Mark, Row};
        let row = |c: DiagChan| Row::channel(c.name.clone(), Mark::Check(c.on), sample(&c), DiagCmd::ToggleChan(c.idx));
        List {
            fixed: vec![Row::command(tr("diag-show-all"), DiagCmd::ShowAll(true)), Row::command(tr("diag-hide-all"), DiagCmd::ShowAll(false))],
            rows: self.diag_chans(pane).into_iter().map(row).collect(),
            stay: true,
        }
    }

    fn menu_entries(&self, m: &OpenMenu) -> Vec<Entry<DiagCmd>> {
        match m.kind {
            MenuKind::Channels => self.channels_entries(m.pane),
            MenuKind::List(_) => Vec::new(),
            MenuKind::Full => {
                let mut v = match m.win() {
                    Window::Circle | Window::Diff => {
                        let diff = m.win() == Window::Diff;
                        let (between, reset, readout) = self.plane_opts(m.pane);
                        dg::plane_menu(diff, self.channels_entries(m.pane), reset, between, readout)
                    }
                    // The vector diagram has no context menu.
                    Window::Vector => return Vec::new(),
                    Window::Freq => dg::freq_menu(self.channels_entries(m.pane)),
                };
                // The visor choice (#156, decision 16) ends every diagram's menu.
                v.push(Entry::Sep);
                v.push(Entry::sub(tr("diag-visors"), self.visor_entries(m.pane)));
                v
            }
        }
    }

    /// Run a diagram command of `pane` (`at` = where a drop-down pops up): the ones every diagram has here, a type's own
    /// in its own function.
    pub fn diag_cmd(&mut self, pane: PaneId, cmd: DiagCmd, at: Pos2) {
        match cmd {
            DiagCmd::Visor(c) => self.insts[pane].visor = c,
            DiagCmd::ChannelsMenu => self.open_diag_menu(pane, MenuKind::Channels, at),
            DiagCmd::ShowAll(_) | DiagCmd::ToggleChan(_) | DiagCmd::TogglePair(_) => self.chan_cmd(pane, cmd),
            DiagCmd::ShowNames => {
                let o = self.opts_mut(pane);
                match pane.kind {
                    Pane::Vector => o.vec_names = !o.vec_names,
                    Pane::Circle => o.circle_names = !o.circle_names,
                    Pane::Differential => o.diff_names = !o.diff_names,
                    Pane::Frequency => {}
                }
            }
            DiagCmd::AngleRef(_) | DiagCmd::ShowValues | DiagCmd::DirectionOnly => self.vector_cmd(pane, cmd),
            DiagCmd::CreatePairs | DiagCmd::ShowReset | DiagCmd::BetweenCursors | DiagCmd::Readout(_) | DiagCmd::Reload | DiagCmd::Zoom(_) | DiagCmd::Pan(..) => self.plane_cmd(pane, cmd),
            DiagCmd::FreqSettings => self.freq_cmd(pane, cmd),
        }
    }

    /// A command of the «Канали» list of `pane`: which of the record's channels and pairs it shows.
    fn chan_cmd(&mut self, pane: PaneId, cmd: DiagCmd) {
        // A copy's list commands change its own choice, never the record (#156).
        if pane.n != 0 {
            self.copy_chan_cmd(pane, cmd);
            return;
        }
        let w = Window::of(pane.kind);
        let Some(d) = self.active_doc_mut() else { return };
        match cmd {
            DiagCmd::ShowAll(on) => {
                match w {
                    Window::Diff => d.dif_pairs.iter_mut().for_each(|p| p.on = on),
                    _ => {
                        // «Показати всі» sets the flag on every listed channel
                        // — the circle's skips one pending a merge (bit 14) —,
                        // «Приховати всі» clears it on all.
                        let chans = doc_chans(d);
                        for c in &chans {
                            if !on || listed(w, c) && !(w == Window::Circle && c.pending) {
                                set_chan_flag(d, w, c, on);
                            }
                        }
                        if w == Window::Circle {
                            d.rx_pairs.iter_mut().for_each(|p| p.on = on);
                        }
                    }
                }
                // Every list command marks the document modified.
                d.set.modified = true;
            }
            DiagCmd::ToggleChan(idx) => {
                let chans = doc_chans(d);
                if let Some(c) = chans.get(idx) {
                    let v = !chan_flag(d, w, c);
                    set_chan_flag(d, w, c, v);
                    d.set.modified = true;
                }
            }
            DiagCmd::TogglePair(j) => {
                let list = if w == Window::Diff { &mut d.dif_pairs } else { &mut d.rx_pairs };
                if let Some(p) = list.get_mut(j) {
                    p.on = !p.on;
                    d.set.modified = true;
                }
            }
            _ => {}
        }
    }

    /// A vector diagram's own command.
    fn vector_cmd(&mut self, pane: PaneId, cmd: DiagCmd) {
        match cmd {
            // The angle reference: saved and modified even when unchanged (a copy's is its own).
            DiagCmd::AngleRef(r) => {
                self.opts_mut(pane).vec_angle_ref = r;
                if pane.n == 0 {
                    if let Some(d) = self.active_doc_mut() {
                        d.set.modified = true;
                    }
                }
            }
            DiagCmd::ShowValues => {
                let o = self.opts_mut(pane);
                o.vec_show_values = !o.vec_show_values;
            }
            DiagCmd::DirectionOnly => {
                let o = self.opts_mut(pane);
                o.vec_direction_only = !o.vec_direction_only;
            }
            _ => {}
        }
    }

    /// A frequency diagram's own command.
    fn freq_cmd(&mut self, pane: PaneId, cmd: DiagCmd) {
        if cmd == DiagCmd::FreqSettings {
            let o = self.opts(pane);
            self.diag.freq_dlg = Some(FreqDialog {
                pane,
                percent: o.freq_percent,
                use_rms: o.freq_use_rms,
                harmonics: o.freq_harmonics.to_string(),
                periods: o.freq_periods.to_string(),
                fail: None,
                radios_on: o.freq_percent,
            })
        }
    }

    /// A circle or differential diagram's own command.
    fn plane_cmd(&mut self, pane: PaneId, cmd: DiagCmd) {
        let diff = pane.kind == Pane::Differential;
        match cmd {
            DiagCmd::CreatePairs => {
                // (A copy's own lists are kept clean by `choice_mut`.)
                if pane.n == 0 {
                    if let Some(d) = self.active_doc_mut() {
                        d.purge_pairs();
                    }
                }
                let _ = self.choice_mut(pane);
                if let Some(sh) = self.shown(pane) {
                    let d = sh.d;
                    let pairs = if diff { sh.dif_pairs().to_vec() } else { sh.rx_pairs().to_vec() };
                    // Both combos open on their first channel
                    // (CB_SETCURSEL 0), so «Додати» is usable at once.
                    let first = doc_chans(d).into_iter().next().map(|c| c.name);
                    self.diag.pair_dlg = Some(PairDialog { pane, diff, pairs, a: first.clone(), b: first, sel: None, list_focus: false });
                }
            }
            DiagCmd::ShowReset => {
                let o = self.opts_mut(pane);
                if diff {
                    o.diff_show_reset = !o.diff_show_reset;
                } else {
                    o.circle_show_reset = !o.circle_show_reset;
                }
            }
            DiagCmd::BetweenCursors => {
                let o = self.opts_mut(pane);
                if diff {
                    o.diff_between = !o.diff_between;
                } else {
                    o.circle_between_cursors = !o.circle_between_cursors;
                }
            }
            DiagCmd::Readout(m) => {
                let o = self.opts_mut(pane);
                if diff {
                    o.diff_values = !o.diff_values;
                } else {
                    // Mutually exclusive; clicking the checked one turns it off.
                    o.circle_readout = if o.circle_readout == m { 0 } else { m };
                }
            }
            DiagCmd::Reload => self.reload_bases(pane),
            DiagCmd::Zoom(zin) => {
                if let Some(g) = self.insts[pane].geom {
                    self.plane_view(pane).zoom(zin, g.char_max, |z| g.ppu_at(z), f64::from(dk()), g.pan);
                }
            }
            DiagCmd::Pan(x_axis, delta) => {
                if let Some(g) = self.insts[pane].geom {
                    let lim = g.limits(self.plane_view(pane));
                    self.plane_view(pane).pan(x_axis, delta, if x_axis { lim.0 } else { lim.1 });
                }
            }
            _ => {}
        }
    }

    /// A list command of copy `pane` on its own choice of the active record's channels and pairs (the record's own
    /// commands are in [`App::chan_cmd`]): the same rules, nothing marked modified.
    fn copy_chan_cmd(&mut self, pane: PaneId, cmd: DiagCmd) {
        let w = Window::of(pane.kind);
        let Some(d) = self.active_doc() else { return };
        let chans = doc_chans(d);
        let Some(c) = self.choice_mut(pane) else { return };
        match cmd {
            DiagCmd::ShowAll(on) if w == Window::Diff => c.dif_pairs.iter_mut().for_each(|p| p.on = on),
            DiagCmd::ShowAll(on) => {
                for ch in &chans {
                    if !on || listed(w, ch) && !(w == Window::Circle && ch.pending) {
                        c.on.insert(ch.name.clone(), on);
                    }
                }
                if w == Window::Circle {
                    c.rx_pairs.iter_mut().for_each(|p| p.on = on);
                }
            }
            DiagCmd::ToggleChan(idx) => {
                if let Some(ch) = chans.get(idx) {
                    let v = c.on.get(&ch.name).copied().unwrap_or(false);
                    c.on.insert(ch.name.clone(), !v);
                }
            }
            DiagCmd::TogglePair(j) => {
                let list = if w == Window::Diff { &mut c.dif_pairs } else { &mut c.rx_pairs };
                if let Some(p) = list.get_mut(j) {
                    p.on = !p.on;
                }
            }
            _ => {}
        }
    }

    /// «Перезавантажити бази характеристик» of diagram `pane`:
    /// load the `*.fvb` bases again; the loader ends on «Немає» there.
    pub fn reload_bases(&mut self, pane: PaneId) {
        let (lib, name, bundled) = crate::app::load_libraries(&crate::i18n::language());
        self.full_library = lib;
        self.source_name = name;
        self.library_bundled = bundled;
        self.reset_planes(pane);
    }

    /// The open diagram menu and the diagram dialogs, once per frame. A menu opened in an outside window is drawn
    /// in that window's pass ([`App::diagram_popup`]); the dialogs always in the main window (#156).
    pub fn diagram_overlays(&mut self, ctx: &egui::Context) {
        if self.outside_diag_menu_here() {
            self.diagram_popup(ctx);
        }
        self.pair_dialog_ui(ctx);
        self.freq_dialog_ui(ctx);
    }

    /// The open diagram menu in the window whose pass `ctx` runs, and the press that closed one swallowed until
    /// the buttons are up there.
    pub(crate) fn diagram_popup(&mut self, ctx: &egui::Context) {
        if let Some(mut m) = self.diag.menu {
            let out = match m.kind {
                MenuKind::List(id) => {
                    // Its toolbar was not drawn in this pass (the pane hidden, another tab in front, no room): it goes.
                    let Some((button, _)) = m.button.filter(|(_, pass)| *pass == ctx.cumulative_pass_nr()) else {
                        self.diag.menu = None;
                        return;
                    };
                    let list = self.diag_list(m.pane, id);
                    crate::diagwin::droplist::show(ctx, MENU_ID, &mut m.pm, button, &list)
                }
                _ => {
                    let entries = self.menu_entries(&m);
                    popmenu::show(ctx, MENU_ID, &mut m.pm, &entries)
                }
            };
            self.diag.menu = (!out.close).then_some(m);
            if out.eat {
                self.diag.menu_eat = true;
            }
            if let Some(c) = out.chosen {
                self.diag_cmd(m.pane, c, m.pm.pos);
            }
        }
        if self.diag.menu_eat && !ctx.input(|i| i.pointer.any_down()) {
            self.diag.menu_eat = false;
        }
    }

    /// List `id` of diagram `pane`, as it is now.
    fn diag_list(&self, pane: PaneId, id: crate::diagwin::ListId) -> crate::diagwin::droplist::List<DiagCmd> {
        match pane.kind {
            Pane::Vector => self.vector_list(pane, id),
            // The other diagrams have their menus still.
            _ => crate::diagwin::droplist::List { fixed: Vec::new(), rows: Vec::new(), stay: false },
        }
    }

    /// Right-click / wheel bookkeeping shared by the windows: opens the
    /// whole menu of `pane` on a right click unless a press is being swallowed.
    fn window_menu_click(&mut self, resp: &egui::Response, pane: PaneId) {
        let w = Window::of(pane.kind);
        // The frequency window shows
        // no menu without a document.
        if w == Window::Freq && self.active_doc().is_none() {
            return;
        }
        if resp.secondary_clicked() && !self.diag.menu_eat {
            // A menu open when this click's press came closes on it and swallows it, as when the press has a pass of
            // its own (#156: an outside window's press and release often share one): not replaced.
            // Only a menu of this window sees this press (one in another window stays as it is, as with two passes).
            if (self.diag.menu.is_some() && self.outside_diag_menu_here() && resp.ctx.input(|i| i.pointer.any_pressed())) || !popmenu::click_ends_pass(&resp.ctx) {
                return;
            }
            if let Some(p) = resp.interact_pointer_pos() {
                self.open_diag_menu(pane, MenuKind::Full, p);
                self.diag_menu_opened_in(resp.ctx.cumulative_pass_nr());
            }
        }
    }

    /// The diagram menu just opened was opened by a click in pass `pass` (`PopMenu::opened_in`).
    fn diag_menu_opened_in(&mut self, pass: u64) {
        if let Some(m) = self.diag.menu.as_mut() {
            m.pm = m.pm.opened_in(pass);
        }
    }

    // ---- circle / differential plane ----

    /// The visible characteristics of plane `pane` as painted, and their extents on the Ω and the power scale.
    fn plane_chars(&self, pane: PaneId) -> (Vec<CharDraw>, [f64; 2]) {
        // Characteristics: extent of every visible one (operate and reset).
        let cs = self.plane(pane);
        let b = cs.block_idx;
        let mut draws = Vec::new();
        // The circle splits them by dimension: the unit
        // «Ohm» upper-cased, then an exact compare —
        // the shipped «OHM» ones go to the Ω extent, any other text
        // (a literal «Ohm» too) to the power one.
        let mut char_ext = [0.0f64; 2];
        if let Some(block) = cs.library.blocks.get(b) {
            for (ci, ch) in block.characteristics.iter().enumerate() {
                let Some(st) = cs.chars.get(&(b, ci)) else { continue };
                if !st.visible {
                    continue;
                }
                let Some(geo) = &st.geo else { continue };
                if geo.bounds.is_some() {
                    let s = usize::from(pane.kind != Pane::Differential && ch.dimension_text != "OHM");
                    char_ext[s] = char_ext[s].max(st.extent);
                }
                // Open polypoints are closed against the visible area.
                let in_view = match self.insts[pane].char_view {
                    Some(v) if fvb_core::geom::depends_on_view(ch) => Some(fvb_core::geom::build_geometry(ch, &st.figs, Some(v))),
                    _ => None,
                };
                let geo = in_view.as_ref().unwrap_or(geo);
                draws.push(CharDraw { pal: ci % 9, op: geo.operate.shapes.clone(), rs: geo.reset.shapes.clone(), ci, curves: fvb_core::geom::has_curves(ch) });
            }
        }
        (draws, char_ext)
    }

    /// The extents plane `pane` is scaled to (Ω, power): its characteristics' `char_ext` and what its loci reach.
    fn plane_extents(&self, pane: PaneId, between: bool, loci: &[Locus], char_ext: [f64; 2]) -> [f64; 2] {
        let mut max = char_ext;
        if pane.kind == Pane::Differential {
            // The differential's scale over its own range.
            if let Some(sh) = self.shown(pane) {
                max[0] = max[0].max(diff_scale_max(sh, diff_scale_range(sh.d, between, sh.k)));
            }
        } else {
            for l in loci {
                let s = usize::from(l.power);
                for p in &l.pts {
                    for v in p {
                        if v.is_finite() {
                            max[s] = max[s].max(v.abs());
                        }
                    }
                }
            }
        }
        max
    }

    /// Paints the plane `f` of `pane`, in this order: the grid with its frame and axes, the texts beside it, the
    /// characteristics, the loci, on a real print what crops them, and the readout table or the legend below.
    fn paint_plane_content(&self, ui: &egui::Ui, p: &egui::Painter, pane: PaneId, f: &PlaneFrame, content: &PlaneContent) {
        let diff = pane.kind == Pane::Differential;
        paint_plane_grid(p, f);
        paint_plane_labels(p, f, diff);
        // What belongs to the plot (characteristics, loci, points) stays inside the grid area: the frame's own lines
        // (a pixel in on the right and bottom) and what lies outside it are not painted over (#424).
        let clip = p.with_clip_rect(f.plot);
        self.paint_plane_chars(&clip, pane, f, content);
        paint_plane_loci(&clip, f, &content.loci, diff);
        crop_printed_plane(p, f);
        if f.table {
            readout_table(p, ui, f.rect, f.layout.text_h, &content.loci, f.layout.readout, diff);
        } else {
            legend(p, ui, f.rect, &content.loci);
        }
    }

    /// The characteristics of plane `pane` over its plot.
    fn paint_plane_chars(&self, clip: &egui::Painter, pane: PaneId, f: &PlaneFrame, content: &PlaneContent) {
        // Characteristics, last first so the first ends on top,
        // only while their extent stays under 800 px (always in a view a zoom rectangle left: they are clipped, #424).
        let Some(ppu) = f.sc.ppu[0].filter(|ppu| f.fitted || f.char_max * ppu < dg::ZOOM_RESET_PX * f64::from(dk())) else { return };
        // The world box the plot shows, as `char_view` measures it.
        let wbox = f.world_box(ppu);
        for d in content.draws.iter().rev() {
            let [op, rs, fl, _] = dg::CHAR_PALETTE[d.pal];
            // A fitted view can be deep: its circles and ellipses are flattened for this view and scale, within a
            // quarter of a point of the true curve where they meet the plot (#424 review; the usual 180 points are
            // many pixels off there).
            let fine = (f.fitted && d.curves)
                .then(|| {
                    let cs = self.plane(pane);
                    let b = cs.block_idx;
                    let ch = cs.library.blocks.get(b)?.characteristics.get(d.ci)?;
                    let st = cs.chars.get(&(b, d.ci))?;
                    Some(fvb_core::geom::build_geometry_fine(ch, &st.figs, Some(wbox), Some(0.25 / ppu)))
                })
                .flatten();
            let (d_op, d_rs) = fine.as_ref().map_or((&d.op, &d.rs), |g| (&g.operate.shapes, &g.reset.shapes));
            // Polygon's whole-pixel points: the scaled offsets
            // truncated (so the slopes fall on the same pixels as GDI's).
            let rings = |shapes: &[Shape]| -> Vec<Vec<Vec<[f32; 2]>>> {
                shapes
                    .iter()
                    .map(|Shape::Region(rr)| rr.iter().filter(|r| r.len() >= 3).map(|r| r.iter().map(|p| [f.origin.x + (p[0] * ppu).trunc() as f32, f.origin.y - (p[1] * ppu).trunc() as f32]).collect()).collect())
                    .collect()
            };
            if content.show_reset {
                for r in rings(d_rs) {
                    paint_region(clip, &r, None, rgb(rs), f.plot);
                }
            }
            let (r, g, bb) = fl;
            for r_ in rings(d_op) {
                paint_region(clip, &r_, Some(crate::theme::alpha(r, g, bb, dg::FILL_ALPHA)), rgb(op), f.plot);
            }
        }
    }

    /// The input of the painted plane `f`, in this order: its scroll bars (painted here too), the wheel, and
    /// the mouse drags, the zoom rectangle painted over the plane. Moves and zooms `view`, for the next paint.
    fn plane_input(&self, ui: &mut egui::Ui, p: &egui::Painter, resp: &egui::Response, pane: PaneId, f: &PlaneFrame, view: &mut PlaneView) {
        plane_scroll_bars(ui, p, pane, f, view);
        self.plane_wheel(ui, resp, pane, f, view);
        self.plane_drags(ui, p, resp, pane, f, view);
    }

    /// The wheel over a plane or its toolbar: one step per wheel notch; Ctrl / Shift count
    /// only with no mouse button held.
    fn plane_wheel(&self, ui: &egui::Ui, resp: &egui::Response, pane: PaneId, f: &PlaneFrame, view: &mut PlaneView) {
        let over_bar = ui.ctx().pointer_hover_pos().is_some_and(|p| {
            self.insts[pane].toolbar.is_some_and(|r| r.contains(p)) && ui.ctx().layer_id_at(p) == Some(ui.layer_id())
        });
        if (resp.hovered() || over_bar) && self.diag.menu.is_none() {
            let (wheels, mods, buttons) = ui.input(|i| (crate::lanes::wheel_deltas(&i.events), i.modifiers, i.pointer.any_down()));
            for delta in wheels {
                let g = f.geom();
                match dg::wheel_action(delta > 0.0, (mods.ctrl || mods.command) && !buttons, mods.shift && !buttons) {
                    WheelAct::Zoom(zin) => {
                        view.zoom(zin, f.char_max, |z| g.ppu_at(z), f64::from(dk()), f.pan);
                    }
                    WheelAct::PanX(d) => {
                        view.pan(true, d, f.lim.0);
                    }
                    WheelAct::PanY(d) => {
                        view.pan(false, d, f.lim.1);
                    }
                }
            }
        }
    }

    /// The right button's drag draws a zoom rectangle and zooms to it on release (Esc cancels), the middle
    /// button's drag pans (#424). Followed from the raw pointer, not as a widget drag: the grid's splitter
    /// below the plane is a primary-button drag of its own. A right press that stays within egui's click
    /// distance is a click and the menu's (`window_menu_click`).
    fn plane_drags(&self, ui: &egui::Ui, p: &egui::Painter, resp: &egui::Response, pane: PaneId, f: &PlaneFrame, view: &mut PlaneView) {
        let cell = f.sc.cell_pt;
        let click_dist = ui.ctx().options(|o| o.input_options.max_click_dist);
        let drag_id = egui::Id::new(("plane-drag", self.insts[pane].uid));
        let mut st: PlaneDrag = ui.data(|d| d.get_temp(drag_id)).unwrap_or_default();
        let (sec, mid) = (egui::PointerButton::Secondary, egui::PointerButton::Middle);
        let (pressed, down, released, at, esc) = ui.input(|i| {
            // Where each button went down in this pass: its own event's position, not the pointer's last one
            // (a press and the moves after it, or its release, often share a pass).
            let press_at = |b| i.events.iter().find_map(|e| match e {
                egui::Event::PointerButton { pos, button, pressed: true, .. } if *button == b => Some(*pos),
                _ => None,
            });
            (
                (press_at(sec), press_at(mid)),
                (i.pointer.button_down(sec), i.pointer.button_down(mid)),
                i.pointer.button_released(sec),
                i.pointer.latest_pos(),
                i.key_pressed(egui::Key::Escape),
            )
        });
        // Taken by the plane when the press is on it and nothing lies over it there (the toolbar, a menu).
        let mine = |p: Pos2| resp.rect.contains(p) && ui.ctx().layer_id_at(p) == Some(ui.layer_id());
        if let Some(p) = pressed.0.filter(|p| mine(*p)) {
            st = PlaneDrag { start: Some(p), ..PlaneDrag::default() };
        }
        if let Some(p) = pressed.1.filter(|p| mine(*p)) {
            st.mid = Some(p);
            st.pan = Vec2::ZERO;
        }
        if let (Some(start), Some(now)) = (st.start, at) {
            st.cancelled |= esc;
            st.active |= start.distance(now) > click_dist;
            let zr = Rect::from_two_pos(f.plot.clamp(start), f.plot.clamp(now));
            if st.active && !st.cancelled && down.0 {
                p.with_clip_rect(f.plot).rect(zr, 0.0, crate::theme::alpha(crate::theme::ACCENT.r(), crate::theme::ACCENT.g(), crate::theme::ACCENT.b(), 40), stroke(dline(1.0), crate::theme::ACCENT));
            }
            if released && st.active && !st.cancelled {
                let pc = zr.center() - f.c;
                // The grid the zoomed view will have: with the scroll bars a zoomed view shows, or without.
                let after = |bars: bool| {
                    let (r, pan, _) = f.layout.place(plane_client(f.full, bars));
                    let (nx, ny) = dg::plane_scale_s(r.width() as i32, r.height() as i32, 1.0, [0.0; 2], f.ps).half_cells;
                    ([2.0 * nx as f32 * cell, 2.0 * ny as f32 * cell], pan)
                };
                view.zoom_to_rect([pc.x, pc.y], [zr.width(), zr.height()], cell, f.sc.upc, after);
            }
        }
        if !down.0 {
            st.start = None;
            st.active = false;
            st.cancelled = false;
        }
        if let (Some(last), Some(now), true) = (st.mid, at, down.1) {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
            st.pan += now - last;
            st.mid = Some(now);
            let (cx, cy) = ((st.pan.x / cell).trunc(), (st.pan.y / cell).trunc());
            st.pan -= Vec2::new(cx * cell, cy * cell);
            view.pan_clamped(true, cx as i32, f.lim.0);
            view.pan_clamped(false, cy as i32, f.lim.1);
        } else if !down.1 {
            st.mid = None;
            st.pan = Vec2::ZERO;
        }
        ui.data_mut(|d| d.insert_temp(drag_id, st));
    }

    /// The circle (`Ohm`) or differential (`Dif`) plane of `pane` below the grid, on the screen: painted and driven.
    pub fn plane_ui(&mut self, ui: &mut egui::Ui, pane: PaneId) {
        let full = ui.available_rect_before_wrap();
        let resp = ui.allocate_rect(full, egui::Sense::click());
        self.window_menu_click(&resp, pane);
        let painter = ui.painter_at(full);
        let Some((f, mut view)) = self.plane_paint(ui, &painter, pane, full) else {
            // Too small to paint, the painter still runs its tail:
            // the differential window's initial
            // push happens on its first paint however small, with this
            // client's limits (a first run at the default frame
            // pushes x only).
            let mut view = *self.plane_view(pane);
            if pane.kind == Pane::Differential && view.initial_pending {
                let mut rect = plane_client(full, dg::scroll_range(view.z).is_some()).shrink(ds(6.0));
                rect.min.y += splitter_rows();
                view.push_lower_left(dg::max_pan(rect.width() as i32, view.z), dg::max_pan((rect.height() - ds(20.0)) as i32, view.z));
                *self.plane_view(pane) = view;
            }
            return;
        };
        self.plane_input(ui, &painter, &resp, pane, &f, &mut view);
        // The differential window's initial view, once after its first paint.
        if pane.kind == Pane::Differential && view.initial_pending {
            view.push_lower_left(f.lim.0, f.lim.1);
            ui.ctx().request_repaint();
        }
        *self.plane_view(pane) = view;
        self.insts[pane].geom = Some(f.geom());
    }

    /// The plane of `pane` on its printed page and in its copied picture: the same paint, no input. The live window's
    /// geometry stays the live window's.
    pub fn plane_page(&mut self, ui: &mut egui::Ui, pane: PaneId) {
        let full = ui.available_rect_before_wrap();
        let painter = ui.painter_at(full);
        let Some((f, mut view)) = self.plane_paint(ui, &painter, pane, full) else { return };
        // A zoomed plane's page carries its bars.
        plane_scroll_bars(ui, &painter, pane, &f, &mut view);
        // The differential window's initial push has no print test: a print consumes it too, after its page is drawn,
        // with the limits from the live window's client; a copied picture, as large as the window, with its own.
        if pane.kind == Pane::Differential && view.initial_pending {
            let live = if print_s().is_some() { self.insts[pane].geom.map(|g| g.limits(&view)) } else { Some(f.lim) };
            if let Some(l) = live {
                view.push_lower_left(l.0, l.1);
                ui.ctx().request_repaint();
            }
        }
        *self.plane_view(pane) = view;
    }

    /// One paint of plane `pane` in `full`, for the screen and the page alike: its layout and the view it was painted
    /// with (reset where the zoom had to go back), which the caller drives and keeps. `None` when it is too small.
    fn plane_paint(&mut self, ui: &egui::Ui, painter: &egui::Painter, pane: PaneId, full: Rect) -> Option<(PlaneFrame, PlaneView)> {
        if self.active_doc().is_some_and(Doc::has_stale_pairs) {
            if let Some(d) = self.active_doc_mut() {
                d.purge_pairs();
            }
        }
        let diff = pane.kind == Pane::Differential;
        let (between, show_reset, readout) = self.plane_opts(pane);
        let mut view = *self.plane_view(pane);
        let bars = dg::scroll_range(view.z);
        let client = plane_client(full, bars.is_some());
        // White below the splitter's 5 rows, which the window keeps.
        painter.rect_filled(Rect::from_min_max(full.min + Vec2::new(0.0, splitter_rows()), full.max), 0.0, Color32::WHITE);
        if client.width() < dpx(121.0) || client.height() < dpx(121.0) {
            return None;
        }
        let (draws, char_ext) = self.plane_chars(pane);
        let _ = self.choice_mut(pane);
        let loci = self.shown(pane).map(|sh| plane_loci(sh, diff, between)).unwrap_or_default();
        let max = self.plane_extents(pane, between, &loci, char_ext);
        let layout = PlaneLayout::new(readout, loci.len());
        let f = PlaneFrame::new(full, bars, layout, &mut view, max, char_ext[0].max(char_ext[1]), ui.ctx().pixels_per_point());
        self.paint_plane_content(ui, painter, pane, &f, &PlaneContent { draws, loci, show_reset });
        // World view of the plot for open polypoints.
        if let Some(ppu) = f.sc.ppu[0] {
            let next = Some(f.world_box(ppu));
            if next != self.insts[pane].char_view {
                self.insts[pane].char_view = next;
                ui.ctx().request_repaint();
            }
        }
        Some((f, view))
    }

    // ---- vector and frequency diagrams ----

    /// Opens the vector or the frequency diagram `pane` on the screen: its place, the white under it and its menu.
    fn open_sheet(&mut self, ui: &mut egui::Ui, pane: PaneId) -> Sheet {
        let full = ui.available_rect_before_wrap();
        let resp = ui.allocate_rect(full, egui::Sense::click());
        let painter = ui.painter_at(full);
        painter.rect_filled(full, 0.0, Color32::WHITE);
        self.window_menu_click(&resp, pane);
        Sheet { avail: full, full, painter }
    }

    /// The vector diagram `pane` on its printed page and in its copied picture.
    pub fn vector_page(&mut self, ui: &mut egui::Ui, pane: PaneId) {
        self.vector_paint(&Sheet::page(ui), pane);
    }

    /// What vector diagram `pane` reads of the active record: for its window and its page. None without a record.
    pub(crate) fn vector_reading(&self, pane: PaneId) -> Option<VectorReading> {
        let o = self.opts(pane);
        let sh = self.shown(pane)?;
        let phasors: Vec<Phasor> = doc_chans(sh.d)
            .into_iter()
            .filter(|c| shown_flag(&sh, c))
            .map(|c| {
                let z = fvb_core::views::finite_or_zero(phasor_of(sh.d, sh.k.0, &c.name).unwrap_or_default());
                Phasor { name: c.name, unit: c.unit, z, color: c.color, shown: c.shown }
            })
            .collect();
        let reference = o.vec_angle_ref.as_deref().and_then(|name| phasor_of(sh.d, sh.k.0, name)).map(fvb_core::views::finite_or_zero);
        let group_max = |current: bool| phasors.iter().filter(|p| p.is_current() == current).map(|p| p.z.norm()).fold(0.0, f64::max);
        let (i_scale, u_scale) = (fvb_core::views::nice_scale(group_max(true)), fvb_core::views::nice_scale(group_max(false)));
        // The table's value cells stay empty until В1 has been placed (so
        // a record just opened, also after a quick-analysis run, shows the
        // rows with empty cells; a click, the В1 toggle or the keys
        // place it and the values stay when it is hidden again).
        Some(VectorReading { phasors, reference, angle_ref: o.vec_angle_ref.clone(), radians: o.vec_radians, dir_only: o.vec_direction_only, u_scale, i_scale, placed: sh.placed })
    }

    fn vector_paint(&mut self, sheet: &Sheet, pane: PaneId) {
        let Sheet { avail, full, ref painter } = *sheet;
        let (show_values, names) = (self.opts(pane).vec_show_values, self.opts(pane).vec_names);
        let _ = self.choice_mut(pane);
        let Some(reading) = self.vector_reading(pane) else { return };
        let s = print_s().unwrap_or(1.0);
        let m = ds(6.0);
        let cy = painter.layout_no_wrap("Ay".to_string(), font(), VECTOR_INK).size().y;
        let h = (3.0 * cy * s / 2.0).floor() / s;
        let rect = (full.left(), full.top(), full.right(), full.bottom());
        let off = vector_header_off(painter, full, [reading.u_scale, reading.i_scale]);
        let lay = dg::vector_layout(rect, (m, ds(10.0)), cy, h, off, reading.phasors.len(), show_values);
        let placed = reading.placed;
        let diagram = VectorPaint { p: painter, full, r: reading, names, s, m, cy, h, sq: (4.0 * cy * s / 5.0).floor() / s, lay };
        diagram.paint(avail, placed);
    }

    /// The frequency diagram `pane` on its printed page and in its copied picture: one panel per shown channel, K + 1 bar
    /// slots each; bars normalised to the channel's largest bin (bin 0 included), labels in percent of the fundamental (or
    /// RMS) or absolute. Geometry in device pixels at the print scale `s`.
    pub fn frequency_page(&mut self, ui: &mut egui::Ui, pane: PaneId) {
        self.frequency_paint(&Sheet::page(ui), pane);
    }

    /// The frequency diagram on the screen.
    pub fn frequency_ui(&mut self, ui: &mut egui::Ui, pane: PaneId) {
        let sheet = self.open_sheet(ui, pane);
        self.frequency_paint(&sheet, pane);
    }

    fn frequency_paint(&mut self, sheet: &Sheet, pane: PaneId) {
        let Sheet { full, ref painter, .. } = *sheet;
        let _ = self.choice_mut(pane);
        let Some(r) = self.freq_reading(pane) else { return };
        let (n, k_max) = (r.chans.len(), r.k_max);
        let s = print_s().unwrap_or(1.0);
        let h = (painter.layout_no_wrap("A".into(), font(), FREQ_INK).size().y * s).round() as i32;
        let dev = |v: f32| (v * s).round() as i32;
        let rect = (dev(full.left()), dev(full.top()), dev(full.right()), dev(full.bottom()));
        let on_paper = print_s().is_some();
        let Some(g) = (if on_paper { dg::freq_geom(rect, s as i32, n, k_max, h) } else { dg::freq_geom_screen(rect, n, k_max, h) }) else { return };
        // In print the panels tile the page by the screen pane's aspect.
        let live = PRINT_PANES.with(|c| c.borrow().as_ref().map(|v| v.iter().find(|(p, _)| *p == pane).map(|x| x.1))).unwrap_or_else(|| self.geo.pane_canvas.iter().find(|(p, _)| *p == pane).map(|x| x.1));
        let screen = live.map_or((0, 0), |r| (r.width() as i32, r.height() as i32));
        let tl = if print_look().is_some() { g.print_tiling(n, k_max, screen) } else { g.screen_tiling(n) };
        let diagram = FreqPaint { p: painter, r, s, g, tl };
        diagram.names();
        diagram.bars();
        diagram.axes();
    }

    /// What frequency diagram `pane` reads of the active record: for its window and its page. None without a record.
    pub(crate) fn freq_reading(&self, pane: PaneId) -> Option<FreqReading> {
        let o = self.opts(pane);
        let sh = self.shown(pane)?;
        let d = sh.d;
        let periods = o.freq_periods.max(1);
        // The harmonics are capped at the Nyquist bin of the window.
        let k_max = o.freq_harmonics.min(d.osc.samples_per_cycle().max(2) * periods / 2);
        let listed = doc_chans(d);
        let chans = freq_chans(&sh).iter().map(|c| c.read(d, &listed, sh.k.0, periods, k_max)).collect();
        Some(FreqReading { chans, periods, k_max, percent: o.freq_percent, use_rms: o.freq_use_rms, line_freq: d.osc.line_freq })
    }

    // ---- dialogs ----

    /// The pair dialog (`DiagCmd::CreatePairs`): the R / X pairs of the circle
    /// diagram or the Iдиф / Iгальм pairs of the differential diagram.
    fn pair_dialog_ui(&mut self, ctx: &egui::Context) {
        let Some(mut dlg) = self.diag.pair_dlg.take() else { return };
        let names: Vec<String> = self.active_doc().map(|d| doc_chans(d).into_iter().map(|c| c.name).collect()).unwrap_or_default();
        let (title, ca, cb) = if dlg.diff {
            (tr("pair-title-diff"), tr("pair-left-diff"), tr("pair-right-diff"))
        } else {
            (tr("pair-title-rx"), tr("pair-left-rx"), tr("pair-right-rx"))
        };
        let mut done: Option<bool> = None;
        // The pair dialog: 393 × 367 DLU (590 × 596 px), every control at its
        // rectangle.
        crate::dialogs::dlg(ctx, title).margin(0.0).collapsible(false).resizable(false).show(ctx, |ui| {
            use crate::dialogs::{dlu, win_button_en, win_combo_list, dlg_font};
            use egui::{Color32, Pos2, Rect, Stroke};
            let (client, _) = ui.allocate_exact_size(crate::dialogs::dlu_size(393, 367), egui::Sense::hover());
            let r = |x, y, w, h| dlu(client, x, y, w, h);
            // The two SS_CENTER labels over the two lists.
            for (lr, t) in [(r(18, 18, 168, 8), &ca), (r(204, 17, 168, 8), &cb)] {
                ui.painter().text(Pos2::new(lr.center().x, lr.top()), egui::Align2::CENTER_TOP, t.as_str(), dlg_font(), Color32::BLACK);
            }
            // The template's order is the tab order: OK, Cancel, the right
            // combo, the left one, «Додати», the list, «Видалити».
            if win_button_en(ui, r(252, 348, 50, 14), &tr("btn-ok"), true, true).clicked() {
                done = Some(true);
            }
            if win_button_en(ui, r(324, 348, 50, 14), &tr("btn-cancel"), false, true).clicked() {
                done = Some(false);
            }
            for (k, (cr, slot)) in [(1, (r(204, 36, 167, 30), &mut dlg.b)), (0, (r(18, 36, 168, 30), &mut dlg.a))] {
                let cur = slot.as_ref().and_then(|v| names.iter().position(|n| n == v)).unwrap_or(0);
                // One span from OK to «Видалити» (the template).
                crate::dialogs::group_continue(ui);
                if let Some(pick) = win_combo_list(ui, cr, egui::Id::new(("pair_combo", k)), &names, cur, !names.is_empty()) {
                    *slot = Some(names[pick].clone());
                }
            }
            // «Додати» needs both channels; the new row is selected.
            crate::dialogs::group_continue(ui);
            if win_button_en(ui, r(324, 60, 49, 14), &tr("btn-add"), false, dlg.a.is_some() && dlg.b.is_some()).clicked() {
                dlg.pairs.push(ChanPair::new(dlg.a.clone().unwrap_or_default(), dlg.b.clone().unwrap_or_default()));
                dlg.sel = Some(dlg.pairs.len() - 1);
            }
            // The list: a white ground in a `border` outline, a white header
            // with `BORDER` separators, a `SUNKEN` grid, the selection
            // `CHECKED` with `ACCENT` text (`SUNKEN` when not focused).
            let lr = r(18, 90, 354, 222);
            let inner = lr.shrink(1.0);
            let p = ui.painter().clone();
            p.rect_filled(lr, 0.0, crate::theme::WINDOW);
            crate::dialogs::frame_outline(&p, lr);
            // At > 100 % the header and rows from the font's height (25 /
            // 17 px at 100 %), the columns at the base units.
            let by = crate::dpi::base_units().1 as f32;
            let (hdr_h, row_h) = (by + 12.0, by + 4.0);
            let hdr = Rect::from_min_size(inner.min, Vec2::new(inner.width(), hdr_h));
            let edge = Stroke::new(1.0f32, crate::theme::BORDER);
            p.hline(hdr.x_range(), hdr.bottom() - 0.5, edge);
            let grid = Stroke::new(1.0f32, crate::theme::SUNKEN);
            let (c1, c2) = (crate::dpi::dx(265.0), crate::dpi::dx(528.0));
            let cols = [(0.0, c1, ca.as_str()), (c1, c2 - c1, cb.as_str())];
            for (x, w, t) in cols {
                let c = Rect::from_min_size(Pos2::new(inner.left() + x, hdr.top()), Vec2::new(w, hdr_h));
                p.vline(c.right() - 1.5, c.y_range(), edge);
                p.vline(c.right() - 0.5, c.bottom()..=inner.bottom(), grid);
                p.with_clip_rect(c).text(Pos2::new(c.left() + 7.0, c.center().y), egui::Align2::LEFT_CENTER, t, dlg_font(), crate::theme::TEXT);
            }
            let mut y = hdr.bottom() + row_h - 0.5;
            while y < inner.bottom() {
                p.hline(inner.x_range(), y, grid);
                y += row_h;
            }
            // The list is a tab stop; a press on it gives it the focus.
            let list_id = egui::Id::new("pair_list");
            ui.interact(Rect::from_min_max(Pos2::new(inner.left(), hdr.bottom()), inner.max), list_id, egui::Sense::click());
            crate::dialogs::group_continue(ui);
            dlg.list_focus = crate::dialogs::tab_stop(ui, list_id, crate::dialogs::StopKind::Other);
            for (i, pair) in dlg.pairs.iter().enumerate() {
                let top = hdr.bottom() + row_h * i as f32;
                if top + row_h > inner.bottom() {
                    break;
                }
                let row = Rect::from_min_size(Pos2::new(inner.left(), top), Vec2::new(cols[1].0 + cols[1].1 - 1.0, row_h - 1.0));
                let sel = dlg.sel == Some(i);
                let lit = sel && dlg.list_focus;
                if sel {
                    p.rect_filled(row, 0.0, if lit { crate::theme::CHECKED } else { crate::theme::SUNKEN });
                }
                for ((x, w, _), t) in cols.into_iter().zip([&pair.a, &pair.b]) {
                    let c = Rect::from_min_size(Pos2::new(inner.left() + x, top), Vec2::new(w - 1.0, row_h - 1.0));
                    p.with_clip_rect(c).text(Pos2::new(c.left() + 6.0, c.center().y), egui::Align2::LEFT_CENTER, t, dlg_font(), if lit { crate::theme::ACCENT } else { crate::theme::TEXT });
                }
                if ui.interact(row, ui.id().with(("pair_row", i)), egui::Sense::click()).clicked() {
                    dlg.sel = Some(i);
                }
            }
            // «Видалити» removes the selected row and selects the next (or last).
            crate::dialogs::group_continue(ui);
            if win_button_en(ui, r(324, 318, 50, 14), &tr("btn-delete"), false, dlg.sel.is_some()).clicked() {
                if let Some(s) = dlg.sel {
                    dlg.pairs.remove(s);
                    dlg.sel = if dlg.pairs.is_empty() { None } else { Some(s.min(dlg.pairs.len() - 1)) };
                }
            }
        });
        let done = done.or_else(|| self.dialog_keys(ctx));
        match done {
            None => self.diag.pair_dlg = Some(dlg),
            Some(false) => {}
            Some(true) => self.apply_pair_dialog(dlg),
        }
    }

    /// OK of the pair dialog: the callers copy the list into the record and mark it modified
    /// on every OK; a copy's dialog sets the copy's own list, nothing marked (#156).
    pub(crate) fn apply_pair_dialog(&mut self, dlg: PairDialog) {
        if dlg.pane.n != 0 {
            if let Some(c) = self.choice_mut(dlg.pane) {
                if dlg.diff {
                    c.dif_pairs = dlg.pairs;
                } else {
                    c.rx_pairs = dlg.pairs;
                }
            }
        } else if let Some(d) = self.active_doc_mut() {
            if dlg.diff {
                d.dif_pairs = dlg.pairs;
            } else {
                d.rx_pairs = dlg.pairs;
            }
            d.set.modified = true;
        }
    }

    /// The frequency settings dialog («Налаштування частотної діаграми»); the
    /// normalisation radios are disabled with absolute values.
    fn freq_dialog_ui(&mut self, ctx: &egui::Context) {
        let Some(mut dlg) = self.diag.freq_dlg.take() else { return };
        // After the message box: the failing field, its text selected.
        let focus = dlg.fail.filter(|_| self.dlg.alerts.is_empty());
        if focus.is_some() {
            dlg.fail = None;
        }
        let mut done: Option<bool> = None;
        crate::dialogs::dlg(ctx, tr("freq-title")).margin(0.0).collapsible(false).resizable(false).show(ctx, |ui| {
            use crate::dialogs::{dlu, win_button, win_edit, win_group, win_label_fit, win_radio_en};
            // The 226 × 222 DLU template (339 × 361 px). The dialog opens
            // with the first edit focused, its text selected.
            let (client, _) = ui.allocate_exact_size(crate::dialogs::dlu_size(226, 222), egui::Sense::hover());
            let first = ui.memory(|m| m.focused().is_none());
            win_group(ui, dlu(client, 12, 12, 204, 54), &tr("freq-group-calc"));
            win_label_fit(ui, dlu(client, 24, 30, 121, 8), &tr("freq-periods"), true, true);
            win_edit(ui, dlu(client, 150, 30, 42, 12), egui::Id::new("fv_freq_periods"), &mut dlg.periods, focus == Some(0) || (first && focus.is_none()));
            win_label_fit(ui, dlu(client, 25, 50, 120, 8), &tr("freq-harmonics"), true, true);
            win_edit(ui, dlu(client, 150, 48, 42, 12), egui::Id::new("fv_freq_harmonics"), &mut dlg.harmonics, focus == Some(1));
            let mut clicked = false;
            win_group(ui, dlu(client, 12, 72, 204, 54), &tr("freq-group-values"));
            if win_radio_en(ui, dlu(client, 24, 88, 95, 12), &tr("freq-absolute"), !dlg.percent, true) {
                dlg.percent = false;
                clicked = true;
            }
            if win_radio_en(ui, dlu(client, 24, 106, 178, 12), &tr("freq-percent"), dlg.percent, true) {
                dlg.percent = true;
                clicked = true;
            }
            win_group(ui, dlu(client, 12, 132, 204, 60), &tr("freq-group-norm"));
            if win_radio_en(ui, dlu(client, 24, 150, 126, 12), &tr("freq-by-fundamental"), !dlg.use_rms, dlg.radios_on) {
                dlg.use_rms = false;
                clicked = true;
            }
            if win_radio_en(ui, dlu(client, 24, 168, 150, 12), &tr("freq-by-rms"), dlg.use_rms, dlg.radios_on) {
                dlg.use_rms = true;
                clicked = true;
            }
            if win_button(ui, dlu(client, 114, 200, 50, 14), &tr("btn-ok"), true).clicked() {
                done = Some(true);
                clicked = true;
            }
            if win_button(ui, dlu(client, 168, 200, 50, 14), &tr("btn-cancel"), false).clicked() {
                done = Some(false);
            }
            if clicked {
                dlg.radios_on = dlg.percent;
            }
        });
        let done = done.or_else(|| self.dialog_keys(ctx));
        match done {
            None => self.diag.freq_dlg = Some(dlg),
            Some(false) => {}
            Some(true) => self.apply_freq_dialog(dlg),
        }
    }

    /// OK of the frequency settings dialog: the fields' values taken, or the message with the
    /// dialog kept.
    pub(crate) fn apply_freq_dialog(&mut self, mut dlg: FreqDialog) {
        let (n, r, f) = self.active_doc().map_or((usize::MAX, 0.0, 50.0), |d| (d.osc.sample_count(), d.osc.rate_r, d.osc.line_freq));
        match freq_exchange_field(&dlg.periods, &dlg.harmonics, n, r, f) {
            Ok((p, h)) => {
                let o = self.opts_mut(dlg.pane);
                (o.freq_percent, o.freq_use_rms, o.freq_periods, o.freq_harmonics) = (dlg.percent, dlg.use_rms, p, h);
            }
            Err((field, m)) => {
                self.dlg.push_alert(m);
                dlg.fail = Some(field);
                self.diag.freq_dlg = Some(dlg);
            }
        }
    }
}

/// The legend strip (circle and differential): below
/// the plot's bottom b (raised by 20m by the caller), a row centred by a
/// signed halving and never clamped (a wide row overflows both sides); per
/// item a Rectangle with a black pen of width m in the item's colour from
/// (x, b + 3) — 3 device px, not scaled in print — 10m square, the name at
/// (x + 16m, b) in (50, 50, 50) on a transparent background, then x +=
/// text width + 22m.
fn legend(p: &egui::Painter, ui: &egui::Ui, rect: Rect, loci: &[Locus]) {
    let gals: Vec<_> = loci.iter().map(|l| (ui.painter().layout_no_wrap(l.name.clone(), font(), TEXT), l.color)).collect();
    let total: f32 = gals.iter().map(|(g, _)| g.size().x + ds(22.0)).sum();
    let mut x = rect.left() + ((rect.width() - total) / 2.0).trunc();
    for (g, col) in gals {
        let sq = Rect::from_min_size(Pos2::new(x, rect.bottom() + dpx(3.0)), Vec2::splat(ds(10.0)));
        p.rect(sq, 0.0, col, stroke(dline(1.0), Color32::BLACK));
        let wdt = g.size().x;
        p.galley(Pos2::new(x + ds(16.0), rect.bottom()), g, TEXT);
        x += wdt + ds(22.0);
    }
}

/// A column of texts in cells `room` wide (#445): all at one size, the smallest any of them needs (down to the
/// fitted texts' floor), and a text that still does not fit cut with an ellipsis at that size. Returns the texts and
/// the size.
fn fit_column(p: &egui::Painter, texts: &[String], room: f32) -> (Vec<String>, f32) {
    let family = font().family;
    let size = font().size;
    let measure = |t: &str, s: f32| p.layout_no_wrap(t.to_string(), FontId::new(s, family.clone()), Color32::WHITE).size().x;
    let room = room.max(0.0);
    let at = texts.iter().map(|t| crate::i18n::fit::fit_with(measure, t, size, room).size).fold(size, f32::min);
    let cut = texts
        .iter()
        .map(|t| if measure(t, at) <= room { t.clone() } else { crate::i18n::fit::fit_with(|t, _| measure(t, at), t, at, room).text })
        .collect();
    (cut, at)
}

/// How far down a text of `size` sits in a row, so that it keeps the middle of the row's full-size text.
fn level_drop(size: f32, cy: f32) -> f32 {
    cy * (1.0 - size / font().size) / 2.0
}

/// The circle diagram's value cells at cursor 1: mode 1
/// `"%s%sj%s %s%s"` of Re and |Im| (`%.3f`, scaled by the prefix chosen on
/// |z|; both «0.0» when |z| is 0), mode 2 `"%.3f %s%s"` of |z| and
/// `"%.2fº"`; a non-finite part leaves the cells empty.
fn circle_cells(l: &Locus, mode: u8) -> [String; 2] {
    let [re, im] = l.c1;
    if !(re.is_finite() && im.is_finite()) {
        return Default::default();
    }
    // A differential pair: Iдиф then Iгальм, each `"%.3f %s%s"`
    // in its own channel's prefix and unit, an exact 0 as «0.0».
    if let Some([ud, ut]) = &l.pair_units {
        let cell = |v: f64, u: &fvb_core::units::Shown| {
            let (s, unit) = fvb_core::views::si_scaled(v, u, &crate::i18n::tr);
            if v == 0.0 {
                // «0.0» alone, no unit.
                "0.0".to_string()
            } else {
                format!("{s:.3} {unit}")
            }
        };
        return [cell(im, ud), cell(re, ut)];
    }
    let z = Complex64::new(re, im);
    let (scaled, unit) = fvb_core::views::si_scaled(z.norm(), &l.unit, &crate::i18n::tr);
    let k = if z.norm() == 0.0 { 1.0 } else { scaled / z.norm() };
    if mode == 1 {
        let sign = if im < 0.0 { "-" } else { "+" };
        let (a, b) = if z.norm() == 0.0 { ("0.0".to_string(), "0.0".to_string()) } else { (format!("{:.3}", re * k), format!("{:.3}", (im * k).abs())) };
        [format!("{a}{sign}j{b} {unit}"), String::new()]
    } else {
        [format!("{:.3} {unit}", z.norm() * k), format!("{:.2}º", im.atan2(re).to_degrees())]
    }
}

/// The circle diagram's readout table, in units of the print multiplier m: no header; at full width the name column
/// the widest name + 30 + ⌊4cy/5⌋ and two value columns of the width of "-0.0000000" + 24 (both reserved in mode 1
/// too). When that is wider than the pane less 6m at each side, [`dg::narrow_table_cols`] narrows the columns
/// continuously to fill that room: the value columns first, down to the widest cell text (a mode 1 text spans both
/// columns) and the angle «-0.00º» plus 2 × 3m of padding, then the names, down to `lead + 3cy` (`lead` the swatch
/// and its gap); texts that still do not fit are drawn at one smaller size per column and then cut with «…»
/// ([`fit_column`]). The table is centred in the pane and the values are centred in their cells at every width. Top
/// at the plot's bottom; rows ⌊3cy/2⌋ with the swatch a Rectangle (black pen, the colour's fill) from (⌊cy/3⌋,
/// ⌊cy/3⌋) to (⌊cy/3⌋ + cy − 1, ⌊3cy/2⌋ − ⌊cy/3⌋), the name at ⌊cy/2⌋ + cy, text ⌊cy/4⌋ down; rules at the top, under
/// every row, at both edges, after the name column and (mode 2) between the values, pen (150, 150, 150) 1 px on
/// screen, (100, 100, 100) ⌊m/2⌋ in print. No rows: nothing.
fn circle_table(p: &egui::Painter, ui: &egui::Ui, rect: Rect, cy: f32, loci: &[Locus], mode: u8) {
    if loci.is_empty() {
        return;
    }
    let width = |t: &str| ui.painter().layout_no_wrap(t.to_string(), font(), TEXT).size().x;
    let names = loci.iter().map(|l| width(&l.name)).fold(0.0, f32::max);
    let name_col = names + ds(30.0) + (4.0 * cy / 5.0).floor();
    let val_col = width("-0.0000000") + ds(24.0);
    let cells: Vec<[String; 2]> = loci.iter().map(|l| circle_cells(l, mode)).collect();
    let pad = ds(3.0);
    let lead = (cy / 2.0).floor() + cy;
    // Mode 1's one text spans both value columns.
    let spans = if mode == 2 { 1.0 } else { 2.0 };
    let need = ((cells.iter().flatten().map(|t| width(t.trim())).fold(0.0, f32::max) + 2.0 * pad) / spans).max(width("-0.00º") + 2.0 * pad);
    let (name_col, val_col) = dg::narrow_table_cols(rect.width() - 2.0 * ds(6.0), name_col, val_col, lead + 3.0 * cy, need);
    let total = name_col + 2.0 * val_col;
    let left = rect.left() + ((rect.width() - total) / 2.0).floor();
    let top = rect.bottom();
    let row_h = (1.5 * cy).floor();
    let rule = match print_s() {
        Some(s) => stroke((s / 2.0).floor() / s, Color32::from_gray(100)),
        None => stroke(dline(1.0), Color32::from_gray(150)),
    };
    let third = (cy / 3.0).floor();
    let px = dpx(1.0);
    let (names, name_size) = fit_column(p, &loci.iter().map(|l| l.name.clone()).collect::<Vec<_>>(), name_col - lead - pad);
    // The value columns: mode 2 one each, mode 1 the first cell across both.
    let cols: Vec<(Vec<String>, f32)> = (0..2).map(|c| fit_column(p, &cells.iter().map(|r| r[c].trim().to_string()).collect::<Vec<_>>(), spans * val_col - 2.0 * pad)).collect();
    for (ri, l) in loci.iter().enumerate() {
        let y = top + row_h * ri as f32;
        let sw = Rect::from_min_max(Pos2::new(left + third, y + third), Pos2::new(left + third + cy - ds(1.0), y + row_h - third));
        p.rect(sw, 0.0, l.color, stroke(px, Color32::BLACK));
        let ty = y + (cy / 4.0).floor();
        p.text(Pos2::new(left + lead, ty + level_drop(name_size, cy)), egui::Align2::LEFT_TOP, &names[ri], FontId::new(name_size, font().family), TEXT);
        for (c, (texts, size)) in cols.iter().enumerate() {
            if texts[ri].is_empty() || (mode != 2 && c == 1) {
                continue;
            }
            let (x0, w) = if mode == 2 { (left + name_col + c as f32 * val_col, val_col) } else { (left + name_col, 2.0 * val_col) };
            p.text(Pos2::new(x0 + w / 2.0, ty + level_drop(*size, cy)), egui::Align2::CENTER_TOP, &texts[ri], FontId::new(*size, font().family), TEXT);
        }
    }
    let bottom = top + row_h * loci.len() as f32;
    for ri in 0..=loci.len() {
        let y = top + row_h * ri as f32;
        p.px_segment([Pos2::new(left, y), Pos2::new(left + total, y)], rule);
    }
    let mut xs = vec![left, left + name_col, left + total];
    if mode == 2 {
        xs.push(left + name_col + val_col);
    }
    for x in xs {
        p.px_segment([Pos2::new(x, top), Pos2::new(x, bottom)], rule);
    }
}

/// The readout table: the circle diagram's and the
/// differential diagram's (rows «Iдиф Iгальм», a value column
/// each) share the layout, [`circle_table`].
fn readout_table(p: &egui::Painter, ui: &egui::Ui, rect: Rect, text_h: f32, loci: &[Locus], mode: u8, diff: bool) {
    // The differential one is on / off with both value columns ruled.
    circle_table(p, ui, rect, text_h, loci, if diff { 2 } else { mode });
}

/// The scroll bars of a zoomed plane, painted and followed.
fn plane_scroll_bars(ui: &mut egui::Ui, p: &egui::Painter, pane: PaneId, f: &PlaneFrame, view: &mut PlaneView) {
    let Some((page, m)) = f.bars else { return };
    // Where the bars meet the window paints its (240) gray square, 16 × 16 at 100 % (#280).
    p.rect_filled(Rect::from_min_max(f.client.max, f.full.max), 0.0, crate::theme::SCROLL_TRACK);
    // ... and the last pixel of the view's white corner, up and left of it, is the same gray (#312; unmeasured at other scales).
    p.rect_filled(Rect::from_min_size(f.client.max - Vec2::splat(1.0), Vec2::splat(1.0)), 0.0, crate::theme::SCROLL_TRACK);
    let hb = Rect::from_min_max(Pos2::new(f.full.left(), f.client.bottom()), Pos2::new(f.client.right(), f.full.bottom()));
    let vb = Rect::from_min_max(Pos2::new(f.client.right(), f.full.top()), Pos2::new(f.full.right(), f.client.bottom()));
    if let Some(pos) = scrollbar(ui, hb, true, view.thumb_pos(true, f.lim.0, m), page, m, (MENU_ID, "h", pane)) {
        view.scroll_to(true, pos, f.lim.0, m);
    }
    if let Some(pos) = scrollbar(ui, vb, false, view.thumb_pos(false, f.lim.1, m), page, m, (MENU_ID, "v", pane)) {
        view.scroll_to(false, pos, f.lim.1, m);
    }
}

/// A plane scroll bar (range 0..10000, page `round(10000/z)`): a click on
/// the track steps ±100, the thumb drags, and under the pointer the bar shows
/// its arrows (painted as the lanes' bar, [`paint_scroll_bar`]) and a right-click opens the
/// system's scroll-bar menu: «Scroll Here» (the thumb centred on the click),
/// the ends (SB_TOP / SB_BOTTOM are taken with their nPos,
/// 0, both ways: both go to 0), the pages and lines (±100 as a click on
/// the track). Returns a new position.
fn scrollbar(ui: &mut egui::Ui, track: Rect, horizontal: bool, pos: i32, page: i32, m: i32, id: impl std::hash::Hash) -> Option<i32> {
    let resp = ui.interact(track, egui::Id::new(id), egui::Sense::click_and_drag());
    let full = if horizontal { track.width() } else { track.height() };
    let thick = if horizontal { track.height() } else { track.width() };
    let arrow = thick.min(full / 2.0);
    let (lo, len) = (arrow, (full - 2.0 * arrow).max(1.0));
    let thumb_len = (len * page as f32 / 10000.0).max(8.0).min(len);
    let free = (len - thumb_len).max(1.0);
    // The position runs to M + 1 (a drag to the end reads 7038 of 10000 - 2963); the thumb sits at the end from M on.
    let pos = pos.clamp(0, m.max(0) + 1);
    // The thumb's place is the whole pixel below (ten steps of a system thumb, whose first BODY rows were
    // 535, 538, 540 ... 554, where rounding gave 536 ... 549; the thumb's own first row, the paler end, is the one
    // above: 534, 537 ...).
    let start = lo + (free * pos.min(m.max(0)) as f32 / m.max(1) as f32).floor();
    let hot = resp.hovered() || resp.dragged();
    let w = thumb_thickness(hot);
    let mid = (thick - w) / 2.0;
    // The thumb is the whole part of its exact length, from the whole pixel of its place, the first and the last of
    // its rows the rounded ends (#312: rows 534 to 594, 61 of them, where an earlier version drew 535 to 594.9); an
    // idle thumb's ends are the paler (147) rows.
    let shown = thumb_len.floor();
    let thumb = if horizontal {
        Rect::from_min_size(Pos2::new(track.left() + start, track.top() + mid.floor()), Vec2::new(shown, w))
    } else {
        Rect::from_min_size(Pos2::new(track.left() + mid.floor(), track.top() + start), Vec2::new(w, shown))
    };
    // Windows 11's bar as the view's (#187), whose arrows are hidden until the pointer is over it (their room kept at
    // both ends).
    paint_scroll_bar(ui.painter(), track, &BarPaint { horizontal, hot, enabled: true, hidden_end: 0.0, thumb: Some(thumb), body_under_ends: false });
    let (thumb_len, start) = (thumb_len, start - lo);
    let at = |q: Pos2| if horizontal { q.x - track.left() - lo } else { q.y - track.top() - lo };
    let names = if horizontal { crate::lanes::scroll_menu_names(true) } else { crate::lanes::scroll_menu_names(false) };
    let menu = crate::lanes::scroll_menu(ui, resp.id, &resp, track, horizontal, names);
    if menu.open {
        return match menu.chosen {
            Some((0, at_click)) => Some((((at_click - lo - thumb_len / 2.0) / free * m as f32).round() as i32).clamp(0, m.max(0) + 1)),
            Some((1 | 2, _)) => Some(0),
            Some((3 | 5, _)) => Some(dg::scroll_step(pos, false, m)),
            Some((4 | 6, _)) => Some(dg::scroll_step(pos, true, m)),
            _ => None,
        };
    }
    // The thumb drags only when the press began on it (a press on the track pages and is not a drag,
    // however the pointer then moves).
    let grab_id = resp.id.with("grab");
    if resp.drag_started() {
        let on_thumb = ui.input(|i| i.pointer.press_origin()).is_some_and(|o| track.contains(o) && at(o) >= start && at(o) < start + thumb_len);
        ui.data_mut(|d| d.insert_temp(grab_id, on_thumb));
    }
    if resp.dragged() && ui.data(|d| d.get_temp::<bool>(grab_id)).unwrap_or(false) {
        let q = resp.interact_pointer_pos()?;
        let v = ((at(q) - thumb_len / 2.0) / free * m as f32).round() as i32;
        return Some(v.clamp(0, m.max(0) + 1));
    }
    // The arrows and the track act on the press (the position ±100) and then repeat while the button is held
    // (#282: the first repeat 0.4 s after the press, then every 0.0625 s, the system's 0.4 s and 0.05 s
    // on its 15.6 ms timer; the track stops once the thumb reaches the pointer).
    let rep_id = resp.id.with("repeat");
    let now = ui.input(|i| i.time);
    let part_at = |q: Pos2| -> i8 {
        let a = at(q);
        if a < 0.0 {
            -1
        } else if a >= len {
            1
        } else if a < start {
            -2
        } else if a < start + thumb_len {
            0
        } else {
            2
        }
    };
    let press = ui.input(|i| i.pointer.primary_pressed().then(|| crate::lanes::press_pos(i)).flatten());
    // Only a press on the bar itself: a menu or a dropdown lying over it takes the press (#296 review).
    let layer = ui.layer_id();
    if let Some(q) = press.filter(|q| track.contains(*q) && ui.ctx().layer_id_at(*q) == Some(layer)) {
        let part = part_at(q);
        if part != 0 {
            ui.data_mut(|d| d.insert_temp(rep_id, (part, now + crate::lanes::SCROLL_REPEAT_FIRST)));
            return Some(dg::scroll_step(pos, part > 0, m));
        }
    }
    if !resp.is_pointer_button_down_on() {
        ui.data_mut(|d| d.remove::<(i8, f64)>(rep_id));
        return None;
    }
    if let Some((part, next)) = ui.data(|d| d.get_temp::<(i8, f64)>(rep_id)) {
        // The next frame at the next repeat's own moment (an even rhythm, as the system's timer), and while the pointer
        // is off the part a quick look again.
        let wake = |at: f64| std::time::Duration::from_secs_f64((at - now).max(0.001));
        // Only while the pointer is on that arrow, or on the track beyond the thumb: a system bar pauses a held
        // arrow or track when the pointer slides off it (a pointer moved off the arrow in 0.1 s gives no repeat).
        let still = resp.interact_pointer_pos().is_some_and(|q| track.contains(q) && part_at(q) == part);
        if !still {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(15));
            // The repeats due while the pointer is off are not made up on its return: the deadline moves on the grid.
            if now >= next {
                ui.data_mut(|d| d.insert_temp(rep_id, (part, crate::lanes::repeats_due(now, next).1)));
            }
        } else if now < next {
            ui.ctx().request_repaint_after(wake(next));
        }
        if now >= next && still {
            // The repeats that fell due since the last frame are all taken, the next deadline kept on the system's
            // grid: a slow frame (the software runner's 7 a second) does not lose steps (#314).
            // At most SCROLL_REPEAT_MAX of them, and on the track one at a time until the thumb reaches the pointer.
            let (due, next_deadline) = crate::lanes::repeats_due(now, next);
            ui.data_mut(|d| d.insert_temp(rep_id, (part, next_deadline)));
            ui.ctx().request_repaint_after(wake(next_deadline));
            let a = resp.interact_pointer_pos().map_or(0.0, at);
            let mut p = pos;
            for k in 0..due {
                if k > 0 && part.abs() == 2 {
                    let s = (free * p.clamp(0, m.max(0)) as f32 / m.max(1) as f32).floor();
                    if (part < 0 && a >= s) || (part > 0 && a < s + thumb_len) {
                        break;
                    }
                }
                p = dg::scroll_step(p, part > 0, m);
            }
            return Some(p);
        }
    }
    None
}

/// The place a vector or frequency diagram paints in ([`App::open_sheet`], [`Sheet::page`]).
struct Sheet {
    /// The pane's, or on a real print the whole sheet's.
    avail: Rect,
    /// The diagram's own rectangle in it.
    full: Rect,
    painter: egui::Painter,
}

impl Sheet {
    /// The place on a printed page or in a copied picture.
    fn page(ui: &mut egui::Ui) -> Sheet {
        let avail = ui.available_rect_before_wrap();
        // A real print: the canvas is the sheet, R inside it, nothing clipped.
        let print_r = PRINT_R.with(std::cell::Cell::get);
        let full = print_r.unwrap_or(avail);
        let painter = if print_r.is_some() { ui.painter().clone() } else { ui.painter_at(full) };
        painter.rect_filled(full, 0.0, Color32::WHITE);
        Sheet { avail, full, painter }
    }
}

/// The ink of the vector and of the frequency diagram's texts.
const VECTOR_INK: Color32 = Color32::from_rgb(20, 20, 20);
const FREQ_INK: Color32 = Color32::from_gray(20);

/// A phasor of the vector diagram: its channel, its value at cursor 1.
pub(crate) struct Phasor {
    pub name: String,
    unit: String,
    pub z: Complex64,
    pub color: Color32,
    /// The unit as the values table shows it.
    pub shown: fvb_core::units::Shown,
}

impl Phasor {
    /// Drawn on the currents' scale, not the voltages'.
    pub fn is_current(&self) -> bool {
        self.unit == "A"
    }
}

#[cfg(test)]
impl Phasor {
    /// One of `unit` with the value `v`.
    pub fn sample(unit: &str, v: f64) -> Phasor {
        Phasor { name: "x".into(), unit: unit.into(), z: Complex64::new(v, 0.0), color: Color32::BLACK, shown: fvb_core::units::Shown::file(unit, false) }
    }
}

/// What a vector diagram shows ([`App::vector_reading`]).
pub(crate) struct VectorReading {
    pub phasors: Vec<Phasor>,
    /// The angle reference channel (none: absolute angles) and its phasor (none: the record has no such channel).
    pub angle_ref: Option<String>,
    pub reference: Option<Complex64>,
    pub radians: bool,
    pub dir_only: bool,
    /// The circle's outer radius for the voltages and for the currents.
    pub u_scale: f64,
    pub i_scale: f64,
    /// The first visor has been placed: the values show.
    pub placed: bool,
}

impl VectorReading {
    /// A phasor's angle, from the reference when there is one.
    pub fn angle(&self, c: &Phasor) -> f64 {
        if self.angle_ref.as_deref() == Some(c.name.as_str()) { 0.0 } else { fvb_core::views::vector_angle(c.z, self.reference) }
    }

    /// The length of a phasor's arrow in a circle of radius `r`.
    pub fn length(&self, c: &Phasor, r: f32) -> f32 {
        let scale = if c.is_current() { self.i_scale } else { self.u_scale };
        if scale <= 0.0 {
            0.0
        } else if self.dir_only {
            r
        } else {
            round_half_up((f64::from(r) * c.z.norm() / scale) as f32)
        }
    }
}

/// The phasor of channel `name` at sample `k`.
fn phasor_of(d: &Doc, k: usize, name: &str) -> Option<Complex64> {
    if let Some(i) = d.osc.analog.iter().position(|c| c.id == name) {
        return d.analysis.phasors.get(i).and_then(|p| p.get(k)).copied();
    }
    d.computed.iter().enumerate().find(|(_, c)| c.name == name).map(|(j, c)| {
        // A pasted channel: its own cache by own time,
        // 0 for a digital one.
        if let Some((t, _)) = d.pasted_times(j) {
            return t.phasor_at(k, &c.pending_phasors);
        }
        match &c.phasors {
            Some(p) => p.get(k).copied().unwrap_or_default(),
            None => fvb_core::freqcorr::phasor_at(d.computed_corr(j), fvb_core::freqcorr::OTHER, &c.samples, k, d.computed_period(j)),
        }
    })
}

/// One paint of the vector diagram's page (its window: `diagwin::vector`): what it shows and the measures its parts
/// share.
struct VectorPaint<'a> {
    p: &'a egui::Painter,
    full: Rect,
    r: VectorReading,
    /// The channels' names at the arrows' tips.
    names: bool,
    /// The print scale (1 on screen).
    s: f32,
    /// The margin, the font's "Ay" height, the table's row height and the swatch's side.
    m: f32,
    cy: f32,
    h: f32,
    sq: f32,
    lay: dg::VectorLayout,
}

/// The values table's columns ([`VectorPaint::columns`]).
struct VectorColumns {
    /// The value cells (magnitude, angle) of the rows; none while the table or its values do not show.
    cells: Vec<[String; 2]>,
    name_w: f32,
    val_w: f32,
    /// The swatch and its gap before a name, and the padding of a cell.
    lead: f32,
    pad: f32,
}

impl VectorPaint<'_> {
    fn measure(&self, t: &str) -> Vec2 {
        self.p.layout_no_wrap(t.to_string(), font(), VECTOR_INK).size()
    }

    /// Paint order: the bottom band (the values table, `values` in its cells, or the legend), the header, circles,
    /// radials and angle labels, then each phasor.
    fn paint(&self, avail: Rect, values: bool) {
        let cols = self.columns(values);
        // A table with no rows draws nothing: its top line alone was a stray rule under the circle (0.8.0 too).
        if self.lay.table && !self.r.phasors.is_empty() {
            self.table(&cols, values);
        } else {
            self.legend(avail);
        }
        let header = vector_header(self.p, self.full, [self.r.u_scale, self.r.i_scale]);
        if self.lay.r <= 0.0 {
            return;
        }
        let mut taken = self.circles();
        taken.push(header);
        self.arrows();
        if self.names {
            self.arrow_names(&taken);
        }
    }

    /// The names at the arrows' tips, over all of them, clear of `taken` and inside the diagram's part of the page.
    fn arrow_names(&self, taken: &[Rect]) {
        let (r, c, ctx) = (self.lay.r, Pos2::new(self.lay.cx, self.lay.cy), self.p.ctx());
        let bold = crate::widgets::text::mono_bold(ctx, font().size);
        let mut named = Vec::new();
        for v in &self.r.phasors {
            let len = self.r.length(v, r);
            if len < ds(crate::diagwin::names::NAMELESS) {
                continue;
            }
            let a = -self.r.angle(v) as f32;
            let dir = Vec2::new(a.sin(), -a.cos());
            let (text, _) = crate::widgets::text::cut_in(ctx, &v.name, &bold, self.full.width() * crate::diagwin::names::SHARE);
            let size = Vec2::new(crate::widgets::text::font_w(ctx, &text, &bold), bold.size * 0.95);
            named.push((crate::diagwin::names::Name { at: c + dir * len, dir, size }, text, v.color));
        }
        let area = self.full.with_max_y(self.lay.b).shrink(ds(2.0));
        let places = crate::diagwin::names::place(&named.iter().map(|n| n.0).collect::<Vec<_>>(), ds(5.0), area, taken);
        for (at, (_, text, color)) in places.into_iter().zip(named) {
            self.p.rect_filled(at, 0.0, Color32::WHITE);
            self.p.text(at.center(), egui::Align2::CENTER_CENTER, text, bold.clone(), color);
        }
    }

    /// The table's columns: names, magnitudes, angles. The values are centred in their cells; a table wider than
    /// the window's room (the window less a margin each side) gives its value columns up to what the values need,
    /// then cuts the names (#445), so the columns follow the window continuously.
    fn columns(&self, values: bool) -> VectorColumns {
        let (m, cy) = (self.m, self.cy);
        let name_w = self.r.phasors.iter().map(|c| self.measure(&c.name).x).fold(0.0, f32::max) + self.sq + 5.0 * m;
        let val_w = self.measure("-0.0000000").x + 4.0 * m;
        let cells: Vec<[String; 2]> = if self.lay.table && values {
            self.r.phasors
                .iter()
                .map(|c| [fvb_core::views::vector_value_text(c.z.norm(), &c.shown, &crate::i18n::tr), fvb_core::views::angle_text(self.r.angle(c), self.r.radians)])
                .collect()
        } else {
            Vec::new()
        };
        let pad = ds(3.0);
        let lead = cy + (cy / 2.0).floor();
        let need = cells.iter().flatten().map(|t| self.measure(t.trim()).x).chain([self.measure("-000.00º").x]).fold(0.0, f32::max) + 2.0 * pad;
        let (name_w, val_w) = dg::narrow_table_cols(self.full.width() - 2.0 * m, name_w, val_w, lead + 3.0 * cy, need);
        VectorColumns { cells, name_w, val_w, lead, pad }
    }

    /// The values table below the circle.
    fn table(&self, cols: &VectorColumns, values: bool) {
        let VectorColumns { ref cells, name_w, val_w, lead, pad } = *cols;
        let (p, full, cy, h, b) = (self.p, self.full, self.cy, self.h, self.lay.b);
        let grid = match print_look() {
            Some(s) => dev_pen(s / 2.0, Color32::from_rgb(100, 100, 100)),
            None => stroke(dline(1.0), Color32::from_rgb(150, 150, 150)),
        };
        let tw = name_w + 2.0 * val_w;
        let xoff = ((full.width() - tw) / 2.0).floor();
        let (x0, x1) = (full.left() + xoff, full.left() + xoff + tw);
        let y1 = b + self.r.phasors.len() as f32 * h;
        p.px_hline(x0..=x1, b, grid);
        let names: Vec<String> = self.r.phasors.iter().map(|c| c.name.clone()).collect();
        let (names, name_size) = fit_column(p, &names, name_w - lead - pad);
        let mag_col = fit_column(p, &cells.iter().map(|c| c[0].trim().to_string()).collect::<Vec<_>>(), val_w - 2.0 * pad);
        let ang_col = fit_column(p, &cells.iter().map(|c| c[1].trim().to_string()).collect::<Vec<_>>(), val_w - 2.0 * pad);
        for (row, c) in self.r.phasors.iter().enumerate() {
            let y = b + row as f32 * h;
            p.px_hline(x0..=x1, y + h, grid);
            let third = (cy / 3.0).floor();
            self.swatch(Rect::from_min_max(Pos2::new(x0 + third, y + third), Pos2::new(x0 + third + cy - ds(1.0), y + h - third)), c.color);
            p.text(Pos2::new(x0 + lead, y + cy / 4.0 + level_drop(name_size, cy)), egui::Align2::LEFT_TOP, &names[row], FontId::new(name_size, font().family), VECTOR_INK);
            if values {
                for ((texts, size), left) in [(&mag_col, x0 + name_w), (&ang_col, x1 - val_w)] {
                    p.text(Pos2::new(left + val_w / 2.0, y + cy / 4.0 + level_drop(*size, cy)), egui::Align2::CENTER_TOP, &texts[row], FontId::new(*size, font().family), VECTOR_INK);
                }
            }
        }
        for x in [x0, x0 + name_w, x1 - val_w, x1] {
            p.px_vline(x, b..=y1, grid);
        }
    }

    fn swatch(&self, r: Rect, color: Color32) {
        self.p.rect_filled(r, 0.0, color);
        self.p.px_rect_stroke(r, 0.0, dev_pen(self.s, Color32::BLACK));
    }

    /// The legend: one centred row (from x = m when it does not fit).
    fn legend(&self, avail: Rect) {
        let (full, m, sq, b) = (self.full, self.m, self.sq, self.lay.b);
        let total: f32 = self.r.phasors.iter().map(|c| self.measure(&c.name).x + 2.0 * m + sq).sum();
        // (On a real print the origin is the page's: the DC's.)
        let real_print = PRINT_PAGE.with(std::cell::Cell::get).is_some();
        let origin = if real_print { avail.left() } else { full.left() };
        let mut x = dg::vector_legend_x(full.left(), origin, full.width(), total, m);
        for c in &self.r.phasors {
            self.swatch(Rect::from_min_size(Pos2::new(x, b + dpx(2.0)), Vec2::splat(sq)), c.color);
            self.p.text(Pos2::new(x + sq + m, b), egui::Align2::LEFT_TOP, &c.name, font(), VECTOR_INK);
            x += self.measure(&c.name).x + 2.0 * m + sq;
        }
    }

    /// The circles, the radials and their angle labels; where the labels are.
    fn circles(&self) -> Vec<Rect> {
        let (painter, s, ps) = (self.p, self.s, print_look());
        let (r, c) = (self.lay.r, Pos2::new(self.lay.cx, self.lay.cy));
        // Circles k·R/n from the outer one in; printed pens are solid
        // (100,100,100) and (50,50,50), ⌊s/3⌋ wide; the count takes R in
        // device pixels.
        let nc = dg::vector_circles(r * s / dk());
        let inner = |a: Pos2, b: Pos2| match ps {
            Some(s) => {
                painter.line_segment([a, b], dev_pen(s / 3.0, Color32::from_rgb(100, 100, 100)));
            }
            // GDI's dotted pen (one pixel column, 3 on, 3 off).
            None if crate::scene::vector() => dots_line(painter, (a.x as i32, a.y as i32), (b.x as i32, b.y as i32), FRAME),
            None => gdi_dots(painter, &span_line(a, b), FRAME),
        };
        for j in (1..=nc).rev() {
            let rr = ((r * s) as usize * j / nc) as f32 / s;
            if let Some(s) = ps {
                let col = if j == nc { Color32::from_rgb(50, 50, 50) } else { Color32::from_rgb(100, 100, 100) };
                painter.circle_stroke(c, rr, dev_pen(s / 3.0, col));
            } else if crate::scene::vector() {
                circle_line(painter, (c.x as i32, c.y as i32), rr as i32, if j == nc { AXES } else { FRAME }, j != nc);
            } else if j == nc {
                // Ellipse's box (2070…2523 about 2297 for a 227 px ring).
                gdi_pixels(painter, &span_circle(c, rr), AXES, false);
            } else {
                gdi_dots(painter, &span_circle(c, rr), FRAME);
            }
        }
        for j in 0..12 {
            let a = j as f32 * std::f32::consts::PI / 6.0;
            inner(c, Pos2::new(round_half_up(c.x + r * a.cos()), round_half_up(c.y + r * a.sin())));
        }
        // 0° up, 180° down, 90° left, −90° right — inside the circle (the
        // offsets in device pixels on paper too).
        let lbl = |deg: &str, rad: &str| if self.r.radians { rad.to_string() } else { deg.to_string() };
        vec![
            painter.text(Pos2::new(c.x + dpx(2.0), c.y - r), egui::Align2::LEFT_TOP, lbl("0º", "0"), font(), VECTOR_INK),
            painter.text(Pos2::new(c.x, c.y + r - dpx(2.0)), egui::Align2::LEFT_BOTTOM, lbl("180º", "π"), font(), VECTOR_INK),
            painter.text(Pos2::new(c.x - r + dpx(7.0), c.y), egui::Align2::LEFT_BOTTOM, lbl("90º", "π/2"), font(), VECTOR_INK),
            painter.text(Pos2::new(c.x + r - dpx(2.0), c.y), egui::Align2::RIGHT_BOTTOM, lbl("-90º", "-π/2"), font(), VECTOR_INK),
        ]
    }

    /// The phasors' arrows.
    fn arrows(&self) {
        let (s, r, c) = (self.s, self.lay.r, Pos2::new(self.lay.cx, self.lay.cy));
        for v in &self.r.phasors {
            let ang = self.r.angle(v);
            let len = self.r.length(v, r);
            // The arrow in the up-pointing frame, turned by θ = −angle.
            let hl = ds(18.0f32).min((len * s / 2.0).floor() / s);
            let w = ((hl * s) as i32 / 5) as f32 / s;
            let (sin, cos) = ((-ang) as f32).sin_cos();
            let rot = |x: f32, y: f32| Pos2::new(round_half_up(x * cos - y * sin + c.x), round_half_up(x * sin + y * cos + c.y));
            let (p0, p1, p2, p3) = (rot(0.0, 0.0), rot(0.0, -len), rot(w, hl - len), rot(-w, hl - len));
            // A pen s wide: solid for V, PS_DOT otherwise — which GDI draws
            // solid once wider than 1, i.e. on paper.
            let pen = dev_pen(s, v.color);
            if v.unit == "V" || s > 1.0 {
                self.p.line_segment([p0, p1], pen);
            } else {
                self.p.extend(egui::Shape::dashed_line(&[p0, p1], pen, ds(3.0), ds(2.0)));
            }
            self.p.add(egui::Shape::convex_polygon(vec![p1, p2, p3], v.color, pen));
        }
    }
}

fn round_half_up(v: f32) -> f32 {
    crate::oscgeom::round_half_up(f64::from(v)) as f32
}

/// A channel on the frequency diagram.
struct FreqChan<'a> {
    name: &'a str,
    color: Color32,
    samples: &'a [f64],
    /// The channel (its frequency correction and k).
    file: Option<ChanKey>,
    /// Its own rate: the window and the correction's rate.
    own_rate: f64,
    /// A pasted lane (its computed index): own samples and correction.
    pend: Option<usize>,
}

/// The channels the frequency diagram `sh` shows. Only the diagram's own flag counts, not the lane's
/// visibility on the oscillogram. Formula channels too, after the file's, in vector order
/// (the whole vector is walked by bit 1).
fn freq_chans<'a>(sh: &Shown<'a>) -> Vec<FreqChan<'a>> {
    let d = sh.d;
    (0..d.osc.analog.len())
        .filter(|i| sh.analog(*i))
        .map(|i| FreqChan { name: &d.osc.analog[i].id, color: d.chans[i].color, samples: d.shown_samples(i), file: Some(ChanKey::Analog(i)), own_rate: d.osc.analog[i].own_rate, pend: None })
        .chain(d.computed.iter().enumerate().filter(|(j, _)| sh.computed(*j) && !d.pending_digital(*j)).map(|(j, c)| match d.pending_of(j) {
            // A pasted analog lane too (only bit 1 is tested;
            // #133): the spectrum at the record's cursor index over the
            // lane's own samples, its own rate's period.
            Some(p) => FreqChan { name: &c.name, color: c.color, samples: &c.pending_own, file: None, own_rate: p.pasted.rate, pend: Some(j) },
            // A formula channel: the record's frequency correction too (#42).
            None => FreqChan { name: &c.name, color: c.color, samples: &c.samples, file: Some(ChanKey::Computed(j)), own_rate: c.own_rate, pend: None },
        }))
        .collect()
}

impl FreqChan<'_> {
    /// Its spectrum over `periods` periods that end at sample `pos`. The spectrum and the RMS sum the samples as the
    /// channel math reads them (times k, each one). `listed`: the record's channels, for its unit.
    fn read(&self, d: &Doc, listed: &[DChan], pos: usize, periods: usize, k_max: usize) -> Spectrum {
        use fvb_core::freqcorr::{of, rms_at, OTHER};
        let (samples, top) = (self.samples, k_max.max(periods));
        let n = d.osc.period_of(self.own_rate).max(2);
        let (bins, rms) = match (self.pend, self.file) {
            (Some(j), _) => (pending_bins(d, j, pos, periods, top), rms_at(pending_corr(d, j), OTHER, samples, pos, n, periods)),
            (None, file) => {
                let rms = match file {
                    Some(ChanKey::Computed(j)) => rms_at(d.computed_corr(j), OTHER, samples, pos, n, periods),
                    Some(ChanKey::Analog(i)) => rms_at(of(&d.osc).map(|c| c.at_rate(self.own_rate)), i, samples, pos, n, periods),
                    _ => rms_at(None, 0, samples, pos, n, periods),
                };
                (freq_bins(d, samples, file, self.own_rate, pos, periods, top), rms)
            }
        };
        let shown = listed
            .iter()
            .find(|c| match (self.pend, self.file) {
                (Some(j), _) | (None, Some(ChanKey::Computed(j))) => c.computed == Some(j),
                (None, Some(ChanKey::Analog(i))) => c.analog == Some(i),
                _ => false,
            })
            .map(|c| c.shown.clone())
            .unwrap_or_default();
        Spectrum { name: self.name.to_string(), color: self.color, shown, bins, rms, magnitude: freq_magnitude(samples, pos, n, periods) }
    }
}

/// A channel's spectrum on the frequency diagram.
pub(crate) struct Spectrum {
    pub name: String,
    pub color: Color32,
    /// Its unit as the readouts show it.
    pub shown: fvb_core::units::Shown,
    /// Bin 0 to the last shown one, and on to the fundamental's.
    pub bins: Vec<f64>,
    pub rms: f64,
    /// The scale of the noise threshold (#93).
    magnitude: f64,
}

/// What a frequency diagram shows: one source for its window, its page and its copied picture.
pub(crate) struct FreqReading {
    pub chans: Vec<Spectrum>,
    pub periods: usize,
    /// The last bin shown.
    pub k_max: usize,
    /// The bars' values in percent, not absolute.
    pub percent: bool,
    /// The percents are of the RMS, not of the fundamental.
    pub use_rms: bool,
    line_freq: f64,
}

impl FreqReading {
    /// Channel `c`'s fundamental.
    pub fn h1(&self, c: &Spectrum) -> f64 {
        c.bins.get(self.periods).copied().unwrap_or(0.0)
    }

    /// Bin `k` of channel `c` in percent of the chosen norm. The fundamental in percent of itself reads 100 (#60).
    pub fn percent_of(&self, c: &Spectrum, k: usize) -> f64 {
        let norm = if self.use_rms { c.rms } else { self.h1(c) };
        fvb_core::views::percent_bar_value(c.bins[k], norm, k == self.periods && !self.use_rms, c.magnitude)
    }

    /// The value at bar `k` of channel `c`.
    pub fn label(&self, c: &Spectrum, k: usize) -> String {
        fvb_core::views::freq_label(if self.percent { self.percent_of(c, k) } else { c.bins[k] }).trim().to_string()
    }

    /// The largest bin shown of channel `c`, which its bars are scaled to; 1 when all are 0.
    pub fn top(&self, c: &Spectrum) -> f64 {
        let max = c.bins[..=self.k_max].iter().copied().fold(0.0, f64::max);
        if max == 0.0 { 1.0 } else { max }
    }

    /// Bin `k`'s frequency.
    pub fn hz(&self, k: usize) -> f64 {
        k as f64 * self.line_freq / self.periods as f64
    }
}

/// One paint of the frequency diagram's page: what it shows and its geometry, in device pixels at the print scale `s`.
struct FreqPaint<'a> {
    p: &'a egui::Painter,
    r: FreqReading,
    s: f32,
    g: dg::FreqGeom,
    tl: dg::FreqTiling,
}

impl FreqPaint<'_> {
    /// A point given in device pixels.
    fn pt(&self, x: i32, y: i32) -> Pos2 {
        Pos2::new(x as f32 / self.s, y as f32 / self.s)
    }

    /// A text's width in device pixels.
    fn width(&self, t: &str) -> i32 {
        (self.p.layout_no_wrap(t.into(), font(), FREQ_INK).size().x * self.s).round() as i32
    }

    /// Pass 1: swatch and name under each panel's row; the x labels
    /// (with several rows their rects are inverted: none).
    fn names(&self) {
        let (p, g, tl) = (self.p, &self.g, &self.tl);
        for (pi, ch) in self.r.chans.iter().enumerate() {
            let (c, r) = tl.cell(pi);
            let yb = tl.row_bottom(g, r);
            let name = format!("{}{}", ch.name, if self.r.percent { ", %" } else { "" });
            let x0 = tl.swatch_x(g, c, self.width(&name));
            let sw = Rect::from_min_max(self.pt(x0, yb + g.dev(3)), self.pt(x0 + g.px(10), yb + g.dev(3) + g.px(10)));
            p.rect_filled(sw, 0.0, ch.color);
            p.px_rect_stroke(sw.shrink(dline(1.0) / 2.0), 0.0, Stroke::new(dline(1.0), Color32::BLACK));
            p.text(self.pt(x0 + g.px(16), yb), egui::Align2::LEFT_TOP, name, font(), FREQ_INK);
            if tl.rows > 1 {
                continue;
            }
            for k in 0..=self.r.k_max {
                let t = dg::freq_x_label(self.r.hz(k));
                if self.width(&t) <= tl.slot1 {
                    let l = g.left + tl.label_left(g, c, k);
                    p.text(self.pt(l, g.b - g.px(18)) + Vec2::new(tl.slot1 as f32 / self.s / 2.0, 0.0), egui::Align2::CENTER_TOP, t, font(), FREQ_INK);
                }
            }
        }
    }

    /// Pass 2: the bars and their value labels.
    fn bars(&self) {
        let (g, tl) = (&self.g, &self.tl);
        if g.plot_h() - g.px(30) - g.h <= 0 {
            return;
        }
        for (pi, ch) in self.r.chans.iter().enumerate() {
            let (c, r) = tl.cell(pi);
            let (row_top, yb) = (g.top + r * tl.row_h, tl.row_bottom(g, r));
            let max = self.r.top(ch);
            for (k, &v) in ch.bins[..=self.r.k_max].iter().enumerate() {
                let t = tl.bar_offset(g, v, max);
                let sl = g.left + tl.slot_left(g, c, k);
                let bl = sl + tl.inset;
                if v != 0.0 {
                    self.bar(bl, row_top + g.px(12) + g.h + t, yb - g.px(18), ch.color);
                }
                self.bar_label(self.r.label(ch, k), (sl, bl), row_top, t);
            }
        }
    }

    /// One bar from its left edge `bl`, `top_dev` to `bottom_dev`.
    fn bar(&self, bl: i32, top_dev: i32, bottom_dev: i32, color: Color32) {
        let si = self.g.s;
        let bar = Rect::from_min_max(self.pt(bl, top_dev), self.pt(bl + self.tl.bar, bottom_dev));
        // A bar with no height: GDI's Rectangle draws nothing under a
        // 1-pixel pen and, under a wider one, a single line of the pen's
        // width centred on the edge (the baseline then covers its middle) (#158).
        // A box one row tall is the same line: the path runs to `bottom - 1`, on the top row (#238). Under
        // the 1-pixel pen (s = 1) it is still a box: GradientFill fills its row and the pen draws it.
        if dg::is_flat_bar(si, bottom_dev - top_dev) {
            if let Some(w) = dg::flat_bar_pen(si, bottom_dev - top_dev) {
                let edge = if bottom_dev - top_dev == 1 { top_dev } else { bottom_dev };
                let y = self.pt(0, edge - w / 2).y;
                // A stroke, so the preview's one-pixel minimum applies (the line is under a preview pixel).
                self.p.hline(bar.left()..=bar.right(), y + w as f32 / self.s / 2.0, stroke(w as f32 / self.s, color));
            }
            return;
        }
        // GradientFill (channel colour at the top to white), then
        // the outline in the channel colour.
        let mut mesh = egui::Mesh::default();
        for (p, col) in [(bar.left_top(), color), (bar.right_top(), color), (bar.right_bottom(), Color32::WHITE), (bar.left_bottom(), Color32::WHITE)] {
            mesh.colored_vertex(p, col);
        }
        mesh.add_triangle(0, 1, 2);
        mesh.add_triangle(0, 2, 3);
        self.p.add(egui::Shape::mesh(mesh));
        self.p.px_rect_stroke(bar.shrink(dline(1.0) / 2.0), 0.0, Stroke::new(dline(1.0), color));
    }

    /// A bar's value above it, centred in its slot (from `sl`), or turned along the bar (from `bl`) when the slot is
    /// too narrow; `t` the bar's top offset in its cell. Measured in the diagrams' own font.
    fn bar_label(&self, label: String, (sl, bl): (i32, i32), row_top: i32, t: i32) {
        let (g, tl) = (&self.g, &self.tl);
        let w = self.width(&label);
        if 6 * w / 5 <= tl.slot {
            let at = self.pt(sl, row_top + t + g.px(6)) + Vec2::new(tl.slot as f32 / self.s / 2.0, 0.0);
            self.p.text(at, egui::Align2::CENTER_TOP, label, font(), FREQ_INK);
        } else {
            let at = self.pt(bl, row_top + g.px(6) + (t + g.h).max(w)) - Vec2::new(dpx(2.0), 0.0);
            let gal = self.p.layout_no_wrap(label, font(), FREQ_INK);
            self.p.add(egui::epaint::TextShape::new(at, gal, FREQ_INK).with_angle(-std::f32::consts::FRAC_PI_2));
        }
    }

    /// The axis pen: n separators down the whole height (in print past
    /// the columns, too) and one baseline per row, `rem` below the bars
    /// when the rows do not divide H.
    fn axes(&self) {
        let (g, tl) = (&self.g, &self.tl);
        let axis = match print_look() {
            Some(s) => dev_pen(s / 2.0, Color32::from_rgb(50, 50, 50)),
            None => stroke(dline(1.0), AXES),
        };
        for c in 0..self.r.chans.len() as i32 {
            let x = g.left + g.px(9) + c * tl.panel_w;
            self.p.px_segment([self.pt(x, g.top + g.px(12) + g.h), self.pt(x, g.bottom - g.px(6) - 1)], axis);
        }
        for idx in 0..tl.rows {
            let y = g.b - 1 - g.px(18) - idx * tl.row_h;
            self.p.px_segment([self.pt(g.left + g.px(6), y), self.pt(g.right - g.px(6), y)], axis);
        }
    }
}

fn header_texts([u, i]: [f64; 2]) -> (String, String) {
    (
        tr_args("diag-header-volts", &[("value", fvb_core::views::vector_header_value(u).into())]),
        tr_args("diag-header-amps", &[("value", fvb_core::views::vector_header_value(i).into())]),
    )
}

/// The header box's x offset from the window's left:
/// `max(0, W − L − Wv − m − 10)`.
fn vector_header_off(painter: &egui::Painter, full: Rect, scales: [f64; 2]) -> f32 {
    let measure = |t: &str| painter.layout_no_wrap(t.to_string(), header_font(print_s()), Color32::BLACK).size().x;
    let (ut, it) = header_texts(scales);
    let m = ds(6.0);
    let l = measure(&tr("diag-header-umax")) + 2.0 * m;
    let w = measure("0.0000").max(measure(&ut)).max(measure(&it)) + 2.0 * m;
    (full.width() - l - w - m - dpx(10.0)).max(0.0)
}

/// The vector header's text font: on paper the em of Inter for the page font's
/// cell height ⌊52·s/5⌋: cell / 1.21 (Inter's ascent + descent
/// over its em, `dpi::inter_line_em`; Arial's is 1.1172), in
/// points here, so a line of text is as high as the cell the header's rows
/// (`header_cy`) are laid out on. On screen the diagram font.
fn header_font(print: Option<f32>) -> FontId {
    match print {
        Some(s) => FontId::proportional(((52.0 * s / 5.0).floor() / crate::dpi::inter_line_em()) / s),
        None => font(),
    }
}

/// The header's text height cy ("Ay" measured with GetTextExtentPoint32 in
/// the DC's font): the page's font
/// is Arial, weight 400, created with a positive lfHeight (a cell height) of
/// ⌊52·s/5⌋, and the box's rows are ⌊3·cy/2⌋. The
/// extent's height is GDI's text height of that font, measured on
/// Windows as 61 px at s = 6 (cell 62, rows of 91 px), one under
/// the cell height, so `⌊52·s/5⌋ − 1` here (assumed for other s) in points;
/// on screen the measured height.
fn header_cy(print: Option<f32>, measured: f32) -> f32 {
    match print {
        Some(s) => ((52.0 * s / 5.0).floor() - 1.0) / s,
        None => measured,
    }
}

/// The vector diagram's header: a box at the top
/// right, (254,250,220) under the window pen, split into two rows and two
/// columns — «U max» / «I max» and the group scales `"%.1f V"` / `"%.1f A"`
/// (`vector_header_value`). Both rows are always drawn. Device offsets 10
/// and m = 6·s, h = ⌊3·cy/2⌋ with cy the height of "Ay"; the label column
/// fits "U max" only, the value column the wider of "0.0000" and both texts. Gives back the box.
fn vector_header(painter: &egui::Painter, full: Rect, [u, i]: [f64; 2]) -> Rect {
    let s = print_s().unwrap_or(1.0);
    let hf = header_font(print_s());
    let ink = Color32::from_rgb(20, 20, 20);
    let measure = |t: &str| painter.layout_no_wrap(t.to_string(), hf.clone(), ink).size();
    let (ut, it) = header_texts([u, i]);
    let (m, ten) = (ds(6.0), dpx(10.0));
    let cy = header_cy(print_s(), measure("Ay").y);
    let h = (3.0 * cy * s / 2.0).floor() / s;
    let l = measure(&tr("diag-header-umax")).x + 2.0 * m;
    let w = measure("0.0000").x.max(measure(&ut).x).max(measure(&it).x) + 2.0 * m;
    let off = vector_header_off(painter, full, [u, i]);
    let x0 = full.left() + off;
    let top = full.top() + ten;
    let pen = match print_s() {
        Some(s) => dev_pen(s / 2.0, Color32::from_rgb(100, 100, 100)),
        None => stroke(dline(1.0), Color32::from_rgb(150, 150, 150)),
    };
    let rect = Rect::from_min_max(Pos2::new(x0, top), Pos2::new(x0 + l + w + m, top + 2.0 * h));
    painter.rect_filled(rect, 0.0, Color32::from_rgb(254, 250, 220));
    painter.px_rect_stroke(rect, 0.0, pen);
    painter.px_vline(x0 + l, top..=top + 2.0 * h, pen);
    painter.px_hline(rect.x_range(), top + h, pen);
    for (row, (label, value)) in [(tr("diag-header-umax"), ut), (tr("diag-header-imax"), it)].into_iter().enumerate() {
        let y = top + cy / 4.0 + row as f32 * h;
        painter.text(Pos2::new(x0 + m, y), egui::Align2::LEFT_TOP, label, hf.clone(), ink);
        painter.text(Pos2::new(x0 + l + m, y), egui::Align2::LEFT_TOP, value, hf.clone(), ink);
    }
    rect
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::Command;
    use crate::testkit::{self, demo_app, event, Harness};

    /// The visor choices of `pane`, from the vector diagram's «Візир» list or the others' «Візири» submenu.
    fn visor_labels(app: &App, pane: PaneId) -> Vec<(String, bool)> {
        if pane.kind == Pane::Vector {
            let l = app.visor_list(pane);
            return l.fixed.into_iter().chain(l.rows).map(|r| (r.text, r.mark == crate::diagwin::droplist::Mark::Radio(true))).collect();
        }
        app.visor_entries(pane)
            .into_iter()
            .filter_map(|e| match e {
                Entry::Item { label, check: Mark::Radio(on), .. } => Some((label, on)),
                _ => None,
            })
            .collect()
    }

    /// Decision 16: a diagram's context menu ends with a «Візири» submenu (the vector diagram, which has no menu, has a
    /// «Візир» list): the record's visors (the default, marked), then the record's visors that exist (vector, frequency) or the pairs of them (circle, differential),
    /// in uk and en; a choice is the diagram's own and does not touch the others.
    #[test]
    fn the_menu_or_the_list_chooses_the_visors_a_diagram_reads() {
        for (lang, rec, sub) in [("uk", "Візири запису", "Візири"), ("en", "Record's visors", "Visors")] {
            let _g = crate::i18n::isolate();
            assert!(crate::i18n::set_language(lang));
            let mut app = demo_app();
            let copy = app.add_copy(Pane::Vector);
            // The menu is the last entry of the full menu of every diagram that has one.
            for pane in [PaneId::FREQUENCY, PaneId::CIRCLE, PaneId::DIFFERENTIAL] {
                let m = OpenMenu { pane, kind: MenuKind::Full, pm: PopMenu::new(1, Pos2::ZERO), button: None };
                match app.menu_entries(&m).last() {
                    Some(Entry::Sub { label, .. }) => assert_eq!(label, sub, "{lang} {pane:?}"),
                    e => panic!("{pane:?}: {e:?}"),
                }
            }
            // No visor shown: only the record's.
            assert_eq!(visor_labels(&app, PaneId::VECTOR), [(rec.to_string(), true)]);
            app.dispatch(Command::ToggleVizir(0));
            app.dispatch(Command::ToggleVizir(2));
            let v = |k: &str| crate::i18n::tr(k);
            assert_eq!(visor_labels(&app, PaneId::VECTOR), [(rec.to_string(), true), (v("visor-v1"), false), (v("visor-v3"), false)]);
            assert_eq!(visor_labels(&app, PaneId::FREQUENCY).len(), 3);
            assert_eq!(visor_labels(&app, PaneId::CIRCLE), [(rec.to_string(), true), (format!("{} / {}", v("visor-v1"), v("visor-v3")), false)]);
            app.dispatch(Command::ToggleVizir(1));
            assert_eq!(visor_labels(&app, PaneId::DIFFERENTIAL).len(), 4, "the record's and three pairs");
            // A choice is the diagram's own and is marked.
            app.diag_cmd(copy, DiagCmd::Visor(VisorChoice::One(2)), Pos2::ZERO);
            assert_eq!(app.insts[copy].visor, VisorChoice::One(2));
            assert_eq!(app.insts[PaneId::VECTOR].visor, VisorChoice::Follow);
            let marked: Vec<String> = visor_labels(&app, copy).into_iter().filter(|(_, on)| *on).map(|(l, _)| l).collect();
            assert_eq!(marked, [v("visor-v3")]);
            app.diag_cmd(PaneId::CIRCLE, DiagCmd::Visor(VisorChoice::Pair(1, 2)), Pos2::ZERO);
            let marked: Vec<String> = visor_labels(&app, PaneId::CIRCLE).into_iter().filter(|(_, on)| *on).map(|(l, _)| l).collect();
            assert_eq!(marked, [format!("{} / {}", v("visor-v2"), v("visor-v3"))]);
            app.diag_cmd(copy, DiagCmd::Visor(VisorChoice::Follow), Pos2::ZERO);
            assert_eq!(visor_labels(&app, copy)[0], (rec.to_string(), true));
        }
    }

    /// A fixed choice the record lacks stays listed with its mark, and the diagram follows the record meanwhile.
    #[test]
    fn a_fixed_visor_the_record_lacks_stays_marked_and_follows() {
        let _g = crate::i18n::isolate();
        let mut app = demo_app();
        app.diag_cmd(PaneId::VECTOR, DiagCmd::Visor(VisorChoice::One(1)), Pos2::ZERO);
        let l = visor_labels(&app, PaneId::VECTOR);
        assert_eq!(l.iter().filter(|(_, on)| *on).count(), 1);
        assert!(!l[0].1, "not the record's");
        let d = app.active_doc().unwrap();
        assert_eq!(app.insts[PaneId::VECTOR].visor.cursors(d), VisorChoice::Follow.cursors(d));
    }

    /// The vector header's units follow the interface language (#348): «В» / «А» in Ukrainian, V / A in English.
    #[test]
    fn the_vector_header_units_follow_the_language() {
        let _g = crate::i18n::isolate();
        let (u, i) = header_texts([100.0, 5.0]);
        assert!(u.ends_with(" В") && i.ends_with(" А"), "{u} {i}");
        assert!(crate::i18n::set_language("en"));
        let (u, i) = header_texts([100.0, 5.0]);
        assert!(u.ends_with(" V") && i.ends_with(" A"), "{u} {i}");
    }

    /// The solid circle of a vector page lies on the pixels GDI's Ellipse draws: from `r - 1` to `r` about the centre
    /// (the walked ring's outer radius is the box's, its pen 1 px).
    #[test]
    fn a_vector_circle_lies_on_the_pixels_of_the_ellipse() {
        let (c, r) = ((60, 50), 40);
        let rec = crate::vector::Recorder::painted(Vec2::new(120.0, 100.0), 1.0, |ctx| circle_line(&ctx.layer_painter(egui::LayerId::background()), c, r, Color32::BLACK, false));
        let rings = rec.rings();
        assert_eq!(rings.len(), 1, "{:?}", rec.calls);
        let (outer, inner, pen) = rings[0];
        assert!((outer - r as f32).abs() < 1e-3 && (inner - (r as f32 - 1.0)).abs() < 1e-3 && pen == 1.0, "{outer} {inner} {pen}");
        // The pixels' own extent: the box from c - r to c + r.
        let px = circle_pixels(c, r);
        let (lo, hi) = (px.iter().map(|p| p.0).min().unwrap(), px.iter().map(|p| p.0).max().unwrap() + 1);
        assert_eq!((c.0 - lo, hi - c.0), (r, r));
    }

    /// The vector header's font is sized so that its text row (Inter's line, 1.21 em) fills the page font's cell:
    /// 62 px at s = 6.
    #[test]
    fn the_header_text_is_as_high_as_the_page_font_cell_on_paper() {
        let f = header_font(Some(6.0));
        assert!((f.size - 62.0 / 1.21 / 6.0).abs() < 1e-3, "{}", f.size);
        assert_eq!(header_font(None).size, font().size);
    }

    /// The page painter hands the vector header the page font's cell ⌊52·s/5⌋ for
    /// every s, also s = 1 (a printer under twice the system dpi), where the
    /// pens and layout keep the screen look.
    #[test]
    fn the_header_at_s_one_uses_the_page_font() {
        assert!((header_font(Some(1.0)).size - 10.0 / crate::dpi::inter_line_em()).abs() < 1e-3);
        assert_eq!(header_cy(Some(1.0), 99.0), 9.0);
        let ctx = egui::Context::default();
        let _ = ctx.run(Default::default(), |_| {});
        let out = ctx.run(Default::default(), |ctx| {
            let painter = ctx.layer_painter(egui::LayerId::background());
            let full = Rect::from_min_size(Pos2::ZERO, egui::vec2(600.0, 400.0));
            with_print_scale(Some(1.0), None, || vector_header(&painter, full, [1234.5, 6.7]));
        });
        let mut sizes = Vec::new();
        for c in &out.shapes {
            if let egui::epaint::Shape::Text(t) = &c.shape {
                sizes.extend(t.galley.job.sections.iter().map(|s| s.format.font_id.size));
            }
        }
        assert_eq!(sizes.len(), 4, "the four header texts");
        assert!(sizes.iter().all(|&z| (z - 10.0 / crate::dpi::inter_line_em()).abs() < 1e-3), "{sizes:?}");
    }

    #[test]
    fn the_header_rows_follow_the_printer_font_height() {
        let cy = header_cy(Some(6.0), 65.0 / 6.0);
        assert_eq!(cy * 6.0, 61.0);
        assert_eq!((3.0 * cy * 6.0 / 2.0).floor(), 91.0);
        assert_eq!(header_cy(None, 16.0), 16.0);
    }

    #[test]
    fn the_zoom_gate_measures_its_own_rectangle() {
        let g = PlaneGeom { w: 100, h: 100, pan: (0, 0), max: [10.0, 10.0], char_max: 10.0, gate: (400, 400), map: None, unzoomed: None };
        assert_eq!(g.ppu_at(1.0), dg::plane_scale(400, 400, 1.0, [10.0, 10.0]).ppu[0]);
        assert_ne!(g.ppu_at(1.0), dg::plane_scale(100, 100, 1.0, [10.0, 10.0]).ppu[0]);
    }

    /// The docked diagram panes and the front one's window.
    struct Panes;

    impl testkit::Frame for Panes {
        fn ui(&mut self, app: &mut App, ctx: &egui::Context) {
            app.diagram_panes(ctx);
            app.render_tab(ctx);
        }
    }

    type H = Harness<Panes>;

    const SCREEN: egui::Vec2 = egui::vec2(1320.0, 860.0);

    impl H {
        fn new(pane: PaneId) -> H {
            let mut app = demo_app();
            app.dispatch(Command::ActivatePane(pane));
            let mut h = Harness::of(app, SCREEN, Panes);
            h.idle(3);
            h
        }

        /// A point inside the plane / vector window of the right column
        /// (the pane is 500 px wide on the right; the grid takes its top).
        fn plane_point(&self) -> Pos2 {
            Pos2::new(SCREEN.x - 260.0, 380.0)
        }

        /// The wheel at [`H::plane_point`].
        fn wheel_plane(&mut self, notches: f32, m: egui::Modifiers) {
            self.wheel(self.plane_point(), notches, m);
        }

        /// A drag of `button` from `from` to `to` in five frames; `release` ends it with the button up (else the
        /// button stays down after the last move).
        fn drag(&mut self, button: egui::PointerButton, from: Pos2, to: Pos2, release: bool) {
            let ev = |at, pressed| event::button(at, button, pressed);
            self.frame(vec![egui::Event::PointerMoved(from), ev(from, true)]);
            for k in 1..=3 {
                let at = from + (to - from) * (k as f32 / 3.0);
                self.frame(vec![egui::Event::PointerMoved(at)]);
            }
            if release {
                self.frame(vec![ev(to, false)]);
                self.frame(vec![]);
            }
        }

        fn escape(&mut self) {
            self.frame(vec![event::key(egui::Key::Escape)]);
        }

        /// The circle plane given an Ω channel, so that it has a scale to zoom.
        fn with_locus(&mut self) {
            let d = self.app.active_doc_mut().unwrap();
            let n = d.osc.sample_count();
            let wave: Vec<f64> = (0..n).map(|k| 1e6 * (k as f64 * 0.3).sin()).collect();
            let mut z = crate::app::Computed::new("Z".into(), "Zf: ()".into(), wave, Color32::RED);
            (z.unit, z.on_circle) = ("Ohm".into(), true);
            d.computed.push(z);
            self.frame(vec![]);
        }

        fn right_click(&mut self, at: Pos2) {
            self.click_at_once(at, egui::PointerButton::Secondary);
            self.idle(1);
        }
    }

    /// Follow-up of #7: the vector table's value cells are empty
    /// until В1 has been placed; placed and hidden again, they stay.
    #[test]
    fn the_vector_table_values_wait_for_the_first_vizir() {
        let mut app = demo_app();
        app.insts[PaneId::VECTOR].opts.vec_show_values = true;
        app.active_doc_mut().unwrap().chans[3].on_vector = true;
        let texts = |app: &mut App| -> Vec<String> {
            let ctx = egui::Context::default();
            let out = ctx.run(egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(500.0, 500.0))), ..Default::default() }, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| app.vector_page(ui, PaneId::VECTOR));
            });
            out.shapes.iter().filter_map(|c| if let egui::Shape::Text(t) = &c.shape { Some(t.galley.text().to_string()) } else { None }).collect()
        };
        // The row's angle cell, «%.2fº» centred in its cell (the axis labels, «90º», have no decimals).
        let value = |t: &Vec<String>| t.iter().any(|s| s.ends_with('º') && s.contains('.'));
        let t = texts(&mut app);
        assert!(t.iter().any(|s| s == "Ia") && !value(&t), "{t:?}");
        let d = app.active_doc_mut().unwrap();
        // The В1 toggle places В1; moved onto sample 0 and hidden again by it,
        // the values stay.
        d.toggle_vizir(0, 500.0, 0.0);
        assert!(d.v_shown[0] && d.v1_placed);
        let t = texts(&mut app);
        assert!(value(&t), "{t:?}");
        let d = app.active_doc_mut().unwrap();
        d.main_cursor = 0;
        d.toggle_vizir(0, 500.0, 0.0);
        assert!(!d.v_shown[0]);
        assert!(value(&texts(&mut app)), "hidden again: the values stay");
    }

    /// #115: the frequency diagram's painter prints the fundamental bar's label as «100» in «% of the
    /// fundamental» mode, also where a plain `(v·100)/v` lands one bit under 100 and would print «100.0».
    #[test]
    fn the_fundamentals_percent_label_is_painted_100() {
        let mut app = demo_app();
        app.insts[PaneId::FREQUENCY].opts.freq_percent = true;
        app.insts[PaneId::FREQUENCY].opts.freq_use_rms = false;
        let periods = app.insts[PaneId::FREQUENCY].opts.freq_periods.max(1);
        let k_max = app.insts[PaneId::FREQUENCY].opts.freq_harmonics;
        // A channel and a cursor position where a plain `(v·100)/v` label would read «100.0».
        let (i, pos) = {
            let d = app.active_doc().unwrap();
            let n = d.osc.samples_per_cycle().max(2);
            let found = (0..d.osc.analog.len()).find_map(|i| {
                (n * periods..d.osc.sample_count()).find_map(|pos| {
                    let v = super::freq_bins(d, d.shown_samples(i), Some(ChanKey::Analog(i)), d.osc.analog[i].own_rate, pos, periods, k_max.min(n * periods / 2).max(periods))[periods];
                    (v != 0.0 && fvb_core::views::freq_label(100.0 * v / v).trim() == "100.0").then_some((i, pos))
                })
            });
            found.expect("a window where (v·100)/v lands under 100")
        };
        let d = app.active_doc_mut().unwrap();
        d.chans.iter_mut().for_each(|c| c.on_freq = false);
        d.chans[i].on_freq = true;
        d.main_cursor = pos;
        let ctx = egui::Context::default();
        let out = ctx.run(egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(900.0, 500.0))), ..Default::default() }, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| app.frequency_ui(ui, PaneId::FREQUENCY));
        });
        let texts: Vec<String> = out.shapes.iter().filter_map(|c| if let egui::Shape::Text(t) = &c.shape { Some(t.galley.text().to_string()) } else { None }).collect();
        assert!(texts.iter().any(|t| t == "100"), "the fundamental reads 100: {texts:?}");
        assert!(!texts.iter().any(|t| t == "100.0"), "never 100.0: {texts:?}");
    }

    /// A pasted analog lane with the pane's bit is drawn on the frequency
    /// diagram like any other channel (#133: only bit 1 is tested): its
    /// legend entry and its bars.
    #[test]
    fn a_pasted_analog_lane_is_drawn_on_the_frequency_diagram() {
        let mut app = demo_app();
        let d = app.active_doc_mut().unwrap();
        d.chans.iter_mut().for_each(|c| c.on_freq = false);
        d.selection.insert(crate::app::ChanKey::Analog(0));
        app.copy_channels_for_merge();
        app.paste_channels_for_merge();
        let periods = app.insts[PaneId::FREQUENCY].opts.freq_periods.max(1);
        let d = app.active_doc_mut().unwrap();
        let n = d.osc.samples_per_cycle().max(2);
        let j = d.computed.iter().position(|c| c.formula == crate::merge_ui::PENDING).expect("the pasted lane");
        d.computed[j].on_freq = true;
        let name = format!("{}, %", d.computed[j].name);
        // A cursor position where the lane's spectrum is not empty.
        let k_max = app.insts[PaneId::FREQUENCY].opts.freq_harmonics.min(n * periods / 2).max(periods);
        let d = app.active_doc().unwrap();
        let pos = (n * periods..d.osc.sample_count())
            .find(|&pos| super::freq_bins(d, &d.computed[j].pending_own, None, d.pending_of(j).unwrap().pasted.rate, pos, periods, k_max)[periods] != 0.0)
            .expect("a window with a spectrum");
        app.active_doc_mut().unwrap().main_cursor = pos;
        let ctx = egui::Context::default();
        let out = ctx.run(egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(900.0, 500.0))), ..Default::default() }, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| app.frequency_ui(ui, PaneId::FREQUENCY));
        });
        let texts: Vec<String> = out.shapes.iter().filter_map(|c| if let egui::Shape::Text(t) = &c.shape { Some(t.galley.text().to_string()) } else { None }).collect();
        assert!(texts.contains(&name), "the pasted lane's legend entry {name:?}: {texts:?}");
        assert!(texts.iter().any(|t| t == "100"), "its fundamental reads 100: {texts:?}");
    }

    /// A pasted lane at its own rate on the frequency diagram takes the
    /// record's frequency correction at that rate (gated on the
    /// record: one segment, a frequency channel selected, not this one; no
    /// test of the channel's kind) and its own rate's window.
    #[test]
    fn a_pasted_lane_at_its_own_rate_is_corrected_on_the_frequency_diagram() {
        let mut app = demo_app();
        let d = app.active_doc_mut().unwrap();
        // A synthetic frequency channel, selected.
        let last = d.osc.analog.len() - 1;
        let len = d.osc.sample_count();
        d.osc.analog[last].phase = "system".into();
        d.osc.analog[last].samples = (0..len).map(|k| 49.3 + 0.0007 * k as f64).collect();
        d.osc.freq_sel = 1;
        assert!(fvb_core::freqcorr::of(&d.osc).is_some());
        d.selection.insert(crate::app::ChanKey::Analog(0));
        app.copy_channels_for_merge();
        app.paste_channels_for_merge();
        let d = app.active_doc_mut().unwrap();
        let j = d.computed.iter().position(|c| c.formula == crate::merge_ui::PENDING).expect("the pasted lane");
        d.pending_of_mut(j).unwrap().pasted.rate = 1234.0;
        d.recompute(false);
        let d = app.active_doc().unwrap();
        let rate = d.pending_of(j).unwrap().pasted.rate;
        let n = d.osc.period_of(rate);
        assert_ne!(n, d.osc.samples_per_cycle(), "a window of its own");
        let corr = fvb_core::freqcorr::of(&d.osc).unwrap().at_rate(rate);
        assert_eq!(corr.fs, rate);
        let x = &d.computed[j].pending_own;
        assert!(!x.is_empty());
        let mut told_apart = false;
        for pos in (3 * n..len).step_by(7) {
            let got = super::pending_bins(d, j, pos, 1, 5);
            assert_eq!(got, fvb_core::freqcorr::spectrum(Some(corr), x, pos, n, 1, 5, d.osc.harmonic1_gain), "pos {pos}");
            told_apart |= got != fvb_core::signal::spectrum(x, pos, n, 1, 5, d.osc.harmonic1_gain);
        }
        assert!(told_apart, "the correction changes the bars somewhere");
    }

    /// The frequency painter draws a pasted lane's bars from `pending_bins` (the record's correction at the
    /// lane's own rate), not from the uncorrected spectrum: the value labels (`freq_percent = false`) read the
    /// corrected bins, at a cursor where a corrected label differs from the uncorrected one.
    #[test]
    fn the_frequency_painter_labels_a_pasted_lane_with_the_corrected_bins() {
        let mut app = demo_app();
        let d = app.active_doc_mut().unwrap();
        d.chans.iter_mut().for_each(|c| c.on_freq = false);
        let last = d.osc.analog.len() - 1;
        let len = d.osc.sample_count();
        d.osc.analog[last].phase = "system".into();
        d.osc.analog[last].samples = (0..len).map(|k| 49.3 + 0.0007 * k as f64).collect();
        d.osc.freq_sel = 1;
        d.selection.insert(crate::app::ChanKey::Analog(0));
        app.copy_channels_for_merge();
        app.paste_channels_for_merge();
        app.insts[PaneId::FREQUENCY].opts.freq_percent = false;
        let periods = app.insts[PaneId::FREQUENCY].opts.freq_periods.max(1);
        let d = app.active_doc_mut().unwrap();
        let j = d.computed.iter().position(|c| c.formula == crate::merge_ui::PENDING).expect("the pasted lane");
        d.pending_of_mut(j).unwrap().pasted.rate = 1234.0;
        d.computed[j].on_freq = true;
        d.recompute(false);
        let d = app.active_doc().unwrap();
        let rate = d.pending_of(j).unwrap().pasted.rate;
        let n = d.osc.period_of(rate).max(2);
        let k_max = app.insts[PaneId::FREQUENCY].opts.freq_harmonics.min(n * periods / 2).max(periods);
        let x = &d.computed[j].pending_own;
        let label = |v: f64| fvb_core::views::freq_label(v).trim().to_string();
        let mut found = None;
        for pos in (3 * n..len).step_by(5) {
            let corrected: Vec<String> = super::pending_bins(d, j, pos, periods, k_max).into_iter().map(label).collect();
            let plain: Vec<String> = fvb_core::signal::spectrum(x, pos, n, periods, k_max, d.osc.harmonic1_gain).into_iter().map(label).collect();
            if let Some(k) = (0..=k_max).find(|&k| corrected[k] != plain[k] && !corrected.contains(&plain[k]) && plain[k] != "0") {
                found = Some((pos, corrected[k].clone(), plain[k].clone()));
                break;
            }
        }
        let (pos, want, not) = found.expect("a cursor where the correction changes a label");
        app.active_doc_mut().unwrap().main_cursor = pos;
        let ctx = egui::Context::default();
        let raw = || egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1300.0, 500.0))), ..Default::default() };
        let mut texts = Vec::new();
        for _ in 0..2 {
            let out = ctx.run(raw(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| app.frequency_ui(ui, PaneId::FREQUENCY));
            });
            texts = out.shapes.iter().filter_map(|c| if let egui::Shape::Text(t) = &c.shape { Some(t.galley.text().to_string()) } else { None }).collect();
        }
        assert!(texts.contains(&want), "the corrected label {want:?}: {texts:?}");
        assert!(!texts.contains(&not), "not the uncorrected {not:?}: {texts:?}");
    }

    #[test]
    fn the_vector_grid_lies_on_gdis_pixels() {
        // GDI's 227 px ring about pixel (2297, 802) spans 2070…2523 and
        // 575…1028; a spoke starts on the centre and leaves out its end.
        let ring = super::circle_pixels((2297, 802), 227);
        let xs = ring.iter().map(|p| p.0);
        let ys = ring.iter().map(|p| p.1);
        assert_eq!((xs.clone().min(), xs.max(), ys.clone().min(), ys.max()), (Some(2070), Some(2523), Some(575), Some(1028)));
        assert_eq!(ring[0], (2523, 802), "counter-clockwise from the right");
        let up = super::line_pixels((2297, 802), (2297, 575));
        assert_eq!((up.len(), up[0], up[up.len() - 1]), (227, (2297, 802), (2297, 576)));
    }

    #[test]
    fn a_circles_box_leaves_out_its_right_and_bottom_edges() {
        // «Защита генераторов (с 2025 г.в.)» on an 8-cell plane
        // reads X ±64, an 8 Ом cell: its largest circle's `Ellipse` box
        // reaches 65 on the right, which GDI leaves out of the path.
        let mut h = H::new(PaneId::CIRCLE);
        let b = h.app.plane(PaneId::CIRCLE).library.blocks.iter().position(|b| b.id == "Защита генераторов (с 2025 г.в.)").expect("the block");
        h.app.plane_mut(PaneId::CIRCLE).block_idx = b;
        h.app.ensure_block_state(PaneId::CIRCLE);
        h.frame(vec![]);
        let g = h.app.insts[PaneId::CIRCLE].geom.as_ref().expect("the circle plane painted");
        assert_eq!(g.max[0], 64.0);
    }

    #[test]
    fn the_shipped_ohm_characteristics_take_the_impedance_scale() {
        // «Защита генераторов» on the circle plane, no loci: the
        // edges read ±66 Ом and 0 Вт, the circles drawn («Ohm» is
        // upper-cased before its exact compare with «OHM»).
        let mut h = H::new(PaneId::CIRCLE);
        let b = h.app.plane(PaneId::CIRCLE).library.blocks.iter().position(|b| b.id == "Защита генераторов").expect("the block");
        h.app.plane_mut(PaneId::CIRCLE).block_idx = b;
        h.app.ensure_block_state(PaneId::CIRCLE);
        h.frame(vec![]);
        let g = h.app.insts[PaneId::CIRCLE].geom.as_ref().expect("the circle plane painted");
        assert!(g.max[0] > 0.0 && g.char_max == g.max[0], "the Ω extent: {:?}", g.max);
        assert_eq!(g.max[1], 0.0, "nothing on the power scale");
    }

    #[test]
    fn circle_wheel_pans_and_zooms_without_egui_plot() {
        let mut h = H::new(PaneId::CIRCLE);
        assert!(h.app.insts[PaneId::CIRCLE].geom.is_some(), "the circle plane painted");
        h.wheel_plane(1.0, egui::Modifiers::NONE);
        assert_eq!(h.app.insts[PaneId::CIRCLE].view.oy, 2, "plain wheel up: oy + 2");
        h.wheel_plane(-1.0, egui::Modifiers::SHIFT);
        assert_eq!(h.app.insts[PaneId::CIRCLE].view.ox, -2, "Shift+wheel down: ox − 2");
        // No block and no Ω locus: the Ω scale is infinite, no zoom.
        h.wheel_plane(1.0, egui::Modifiers::CTRL);
        assert_eq!(h.app.insts[PaneId::CIRCLE].view.z, 1.0, "no Ω locus: Ctrl+wheel cannot zoom");
        let d = h.app.active_doc_mut().unwrap();
        let n = d.osc.sample_count();
        // Large enough that the characteristics fit the zoomed Ω scale.
        let wave: Vec<f64> = (0..n).map(|k| 1e6 * (k as f64 * 0.3).sin()).collect();
        let mut z = crate::app::Computed::new("Z".into(), "Zf: ()".into(), wave, Color32::RED);
        (z.unit, z.on_circle) = ("Ohm".into(), true);
        d.computed.push(z);
        h.frame(vec![]);
        h.wheel_plane(1.0, egui::Modifiers::CTRL);
        assert_eq!(h.app.insts[PaneId::CIRCLE].view.z, 1.5, "Ctrl+wheel up: ×1.5");
        h.wheel_plane(-1.0, egui::Modifiers::CTRL);
        assert_eq!((h.app.insts[PaneId::CIRCLE].view.z, h.app.insts[PaneId::CIRCLE].view.ox, h.app.insts[PaneId::CIRCLE].view.oy), (1.0, 0, 0), "back to z = 1 resets the pans");
    }

    /// #431: a circle plane that shows only a power locus (no Ω locus, no characteristic) has no Ω scale; it zooms on
    /// its power scale, by the wheel and by the right button's rectangle alike.
    #[test]
    fn a_circle_plane_with_only_a_power_locus_zooms_on_its_power_scale() {
        let mut h = H::new(PaneId::CIRCLE);
        let d = h.app.active_doc_mut().unwrap();
        let n = d.osc.sample_count();
        let wave: Vec<f64> = (0..n).map(|k| 1e3 * (k as f64 * 0.3).sin()).collect();
        let mut p = crate::app::Computed::new("P".into(), "Zf: ()".into(), wave, Color32::RED);
        (p.unit, p.on_circle) = ("W".into(), true);
        d.computed.push(p);
        h.frame(vec![]);
        let g = h.app.insts[PaneId::CIRCLE].geom.expect("the circle plane painted");
        assert!(g.max[0] == 0.0 && g.max[1] > 0.0, "only the power scale: {:?}", g.max);
        h.wheel_plane(1.0, egui::Modifiers::CTRL);
        assert_eq!(h.app.insts[PaneId::CIRCLE].view.z, 1.5, "Ctrl+wheel up: ×1.5");
        h.wheel_plane(-1.0, egui::Modifiers::CTRL);
        assert_eq!(h.app.insts[PaneId::CIRCLE].view.z, 1.0, "and back");
        let at = h.plane_point();
        h.drag(egui::PointerButton::Secondary, at + Vec2::new(30.0, -90.0), at + Vec2::new(130.0, -20.0), true);
        let v = h.app.insts[PaneId::CIRCLE].view;
        assert!(v.z > 1.0 && v.fit.is_some_and(|f| f.upc[1] > 0.0), "the rectangle zoomed the power scale: {v:?}");
        h.frame(vec![]);
        assert!(h.app.insts[PaneId::CIRCLE].view.z > 1.0, "and the zoom stays: {:?}", h.app.insts[PaneId::CIRCLE].view);
    }

    #[test]
    fn a_right_drag_zooms_the_plane_to_its_rectangle() {
        let mut h = H::new(PaneId::CIRCLE);
        h.with_locus();
        let at = h.plane_point();
        let before = h.app.insts[PaneId::CIRCLE].view;
        h.drag(egui::PointerButton::Secondary, at + Vec2::new(30.0, -90.0), at + Vec2::new(130.0, -20.0), true);
        let v = h.app.insts[PaneId::CIRCLE].view;
        assert!(v.z > before.z, "the plane zoomed in: {before:?} -> {v:?}");
        assert!(h.app.diag.menu.is_none(), "a drag is not a click: no menu");
        assert!(v.ox != before.ox || v.oy != before.oy, "the origin moved: {v:?}");
        assert!(v.ox < 0 && v.oy > 0, "a rectangle up and right of the centre brings that part to the middle: the origin goes down and left: {v:?}");
    }

    #[test]
    fn escape_drops_a_zoom_rectangle() {
        let mut h = H::new(PaneId::CIRCLE);
        h.with_locus();
        let at = h.plane_point();
        h.drag(egui::PointerButton::Secondary, at + Vec2::new(30.0, -90.0), at + Vec2::new(130.0, -20.0), false);
        h.escape();
        let to = at + Vec2::new(130.0, -20.0);
        h.frame(vec![event::button(to, egui::PointerButton::Secondary, false)]);
        h.frame(vec![]);
        assert_eq!(h.app.insts[PaneId::CIRCLE].view.z, 1.0, "cancelled: no zoom");
        assert!(h.app.diag.menu.is_none(), "and no menu either");
    }

    #[test]
    fn a_short_right_click_opens_the_menu_and_does_not_zoom() {
        let mut h = H::new(PaneId::CIRCLE);
        h.with_locus();
        let at = h.plane_point();
        let before = h.app.insts[PaneId::CIRCLE].view;
        h.right_click(at);
        assert!(h.app.diag.menu.is_some(), "the menu opened");
        assert_eq!(h.app.insts[PaneId::CIRCLE].view, before, "the view did not change");
    }

    #[test]
    fn a_right_press_that_slips_a_few_pixels_is_still_a_click() {
        let mut h = H::new(PaneId::CIRCLE);
        h.with_locus();
        let at = h.plane_point();
        let before = h.app.insts[PaneId::CIRCLE].view;
        h.drag(egui::PointerButton::Secondary, at, at + Vec2::new(3.0, 2.0), true);
        assert!(h.app.diag.menu.is_some(), "within the click distance: the menu");
        assert_eq!(h.app.insts[PaneId::CIRCLE].view, before, "and no zoom");
    }

    #[test]
    fn a_right_drag_in_a_copy_changes_only_its_own_view() {
        let mut h = H::new(PaneId::CIRCLE);
        h.with_locus();
        let copy = h.app.add_copy(Pane::Circle);
        // A new diagram starts clean (#426): it is given the Ω channel too, for a scale to zoom.
        h.app.choice_mut(copy).expect("its choice").on.insert("Z".into(), true);
        h.idle(3);
        let first = h.app.insts[PaneId::CIRCLE].view;
        let at = h.plane_point();
        h.drag(egui::PointerButton::Secondary, at + Vec2::new(30.0, -90.0), at + Vec2::new(130.0, -20.0), true);
        assert!(h.app.insts[copy].view.z > 1.0, "the copy zoomed: {:?}", h.app.insts[copy].view);
        assert_eq!(h.app.insts[PaneId::CIRCLE].view, first, "the first diagram's view stayed");
        h.drag(egui::PointerButton::Middle, at, at + Vec2::new(2.0 * dg::cell_px() as f32, 0.0), true);
        assert_eq!(h.app.insts[PaneId::CIRCLE].view, first, "and a middle drag too");
    }

    #[test]
    fn a_drag_whose_press_and_moves_share_one_pass_starts_at_the_press() {
        let mut h = H::new(PaneId::CIRCLE);
        h.with_locus();
        let at = h.plane_point();
        let (from, to) = (at + Vec2::new(30.0, -90.0), at + Vec2::new(130.0, -20.0));
        let ev = |pos, pressed| event::button(pos, egui::PointerButton::Secondary, pressed);
        h.frame(vec![egui::Event::PointerMoved(from), ev(from, true), egui::Event::PointerMoved(to), ev(to, false)]);
        h.frame(vec![]);
        assert!(h.app.insts[PaneId::CIRCLE].view.z > 1.0, "a quick drag in one pass zooms: {:?}", h.app.insts[PaneId::CIRCLE].view);
    }

    impl H {
        /// The plane given its first block with characteristics (the circle's shipped Ω block), so that it has a
        /// scale and the wheel's 400 px gate applies.
        fn with_block(&mut self, pane: PaneId) {
            let lib = &self.app.plane(pane).library;
            let b = if pane.kind == Pane::Circle {
                lib.blocks.iter().position(|b| b.id == "Защита генераторов").expect("the shipped block")
            } else {
                (0..lib.blocks.len()).find(|&b| !lib.blocks[b].characteristics.is_empty()).expect("a differential block")
            };
            self.app.plane_mut(pane).block_idx = b;
            self.app.ensure_block_state(pane);
            self.idle(3);
        }

        fn map(&self, pane: PaneId) -> PlaneMap {
            self.app.insts[pane].geom.and_then(|g| g.map).expect("the plane painted")
        }
    }

    /// The plane's coordinates (units of the Ω scale) of a screen point under the paint `m`.
    fn world(m: &PlaneMap, p: Pos2) -> [f64; 2] {
        let ppu = m.ppu[0].expect("an Ω scale");
        [f64::from(p.x - m.origin.x) / ppu, f64::from(m.origin.y - p.y) / ppu]
    }

    /// A right drag over `r` makes the view that rectangle (the maintainer's decision on the smoke test of #424): the
    /// grid's centre is the rectangle's centre, the whole rectangle lies inside the grid and one of its sides spans the
    /// grid's (the plane keeps one scale for both axes). Within half a pixel of the new view. Returns the scale's growth.
    fn assert_zooms_to(h: &mut H, pane: PaneId, r: Rect) -> f64 {
        let m0 = h.map(pane);
        assert!(m0.frame.contains_rect(r), "the rectangle {r:?} lies in the grid {:?}", m0.frame);
        let (a, b) = (world(&m0, r.left_bottom()), world(&m0, r.right_top()));
        h.drag(egui::PointerButton::Secondary, r.min, r.max, true);
        h.idle(3);
        assert!(h.app.diag.menu.is_none(), "a drag is not a click: no menu");
        let m1 = h.map(pane);
        let tol = 0.5 / m1.ppu[0].expect("an Ω scale");
        let (fa, fb) = (world(&m1, m1.frame.left_bottom()), world(&m1, m1.frame.right_top()));
        let grew = m1.ppu[0].unwrap() / m0.ppu[0].unwrap();
        for k in 0..2 {
            let (rc, fc) = ((a[k] + b[k]) / 2.0, (fa[k] + fb[k]) / 2.0);
            assert!((rc - fc).abs() <= tol, "axis {k}: the view's centre {fc} is the rectangle's {rc} (±{tol}); ×{grew}");
            assert!(a[k] >= fa[k] - tol && b[k] <= fb[k] + tol, "axis {k}: the rectangle {}…{} inside the view {}…{}; ×{grew}", a[k], b[k], fa[k], fb[k]);
        }
        let touch = (0..2).any(|k| ((b[k] - a[k]) - (fb[k] - fa[k])).abs() <= 2.0 * tol);
        assert!(touch, "one side of the rectangle {a:?}…{b:?} spans the view {fa:?}…{fb:?}; ×{grew}");
        if let (Some(p0), Some(p1)) = (m0.ppu[1], m1.ppu[1]) {
            assert!((p1 / p0 - grew).abs() < 1e-9 * grew, "the power scale grew as the Ω one: {} against {grew}", p1 / p0);
        }
        grew
    }

    /// The smoke test's moderate rectangle on the circle (about ×1.47): it was refused, the next round scale being too far.
    #[test]
    fn a_moderate_rectangle_zooms_the_circle_exactly() {
        let mut h = H::new(PaneId::CIRCLE);
        h.with_block(PaneId::CIRCLE);
        let f = h.map(PaneId::CIRCLE).frame;
        let r = Rect::from_center_size(f.center() + Vec2::new(14.0, -9.0), Vec2::new(f.width() / 1.47, f.height() / 1.47 * 0.9));
        let grew = assert_zooms_to(&mut h, PaneId::CIRCLE, r);
        assert!(grew > 1.3 && grew < 1.7, "about ×1.47 (the scroll bars take a little of the grid): ×{grew}");
    }

    /// The smoke test's ×1.9 on the differential plane.
    #[test]
    fn a_moderate_rectangle_zooms_the_differential_plane_exactly() {
        let mut h = H::new(PaneId::DIFFERENTIAL);
        h.with_block(PaneId::DIFFERENTIAL);
        let f = h.map(PaneId::DIFFERENTIAL).frame;
        let r = Rect::from_center_size(f.center() + Vec2::new(-11.0, 7.0), Vec2::new(f.width() / 1.9 * 0.93, f.height() / 1.9));
        let grew = assert_zooms_to(&mut h, PaneId::DIFFERENTIAL, r);
        assert!(grew > 1.7 && grew < 2.1, "about ×1.9: ×{grew}");
    }

    /// A ×6 rectangle goes past the wheel's 400 px gate (the gate capped it at about ×1.65).
    #[test]
    fn a_rectangle_zooms_past_the_wheels_gate() {
        let mut h = H::new(PaneId::CIRCLE);
        h.with_block(PaneId::CIRCLE);
        let f = h.map(PaneId::CIRCLE).frame;
        let r = Rect::from_center_size(f.center() + Vec2::new(-20.0, 12.0), f.size() / 6.0);
        let grew = assert_zooms_to(&mut h, PaneId::CIRCLE, r);
        assert!(grew > 5.0, "×6, not the gate's ×1.65: ×{grew}");
    }

    /// A rectangle in the grid's corner is centred exactly: whole-cell pans and the pan limit moved it by cells.
    #[test]
    fn a_rectangle_off_the_centre_becomes_the_views_centre() {
        let mut h = H::new(PaneId::CIRCLE);
        h.with_block(PaneId::CIRCLE);
        let f = h.map(PaneId::CIRCLE).frame;
        let r = Rect::from_min_size(f.min + Vec2::new(7.0, 5.0), f.size() / 3.3);
        assert_zooms_to(&mut h, PaneId::CIRCLE, r);
        // And again from the zoomed view, in the other corner.
        let f = h.map(PaneId::CIRCLE).frame;
        let r = Rect::from_min_max(f.max - f.size() / 2.7, f.max - Vec2::new(6.0, 4.0));
        assert_zooms_to(&mut h, PaneId::CIRCLE, r);
    }

    /// A tall rectangle: its height decides, its width lies inside the view.
    #[test]
    fn a_tall_rectangle_fits_by_its_height() {
        let mut h = H::new(PaneId::CIRCLE);
        h.with_block(PaneId::CIRCLE);
        let f = h.map(PaneId::CIRCLE).frame;
        let r = Rect::from_center_size(f.center() + Vec2::new(31.0, 17.0), Vec2::new(f.width() / 9.0, f.height() / 4.0));
        assert_zooms_to(&mut h, PaneId::CIRCLE, r);
        let m = h.map(PaneId::CIRCLE);
        assert_ne!(m.upc[0], crate::diagram::nice_up(m.upc[0]), "a non-round scale: {}", m.upc[0]);
    }

    /// Ctrl + wheel from the view a rectangle left: ×1.5 / ⅔ of its own (non-round) scale about the plot's centre, so a
    /// rectangle off the origin stays in the middle (review of #424, Important 1).
    #[test]
    fn the_wheel_after_a_rectangle_steps_its_own_scale() {
        let mut h = H::new(PaneId::CIRCLE);
        h.with_locus();
        let f = h.map(PaneId::CIRCLE).frame;
        let r = Rect::from_min_size(f.min + Vec2::new(8.0, 6.0), f.size() / 3.0);
        assert_zooms_to(&mut h, PaneId::CIRCLE, r);
        let m0 = h.map(PaneId::CIRCLE);
        let centre = |m: &PlaneMap| world(m, m.frame.center());
        let half = |m: &PlaneMap| 0.5 / m.ppu[0].unwrap();
        h.wheel_plane(1.0, egui::Modifiers::CTRL);
        let m1 = h.map(PaneId::CIRCLE);
        assert!((m0.upc[0] / m1.upc[0] - 1.5).abs() < 1e-9, "in: {} -> {}", m0.upc[0], m1.upc[0]);
        for k in 0..2 {
            assert!((centre(&m1)[k] - centre(&m0)[k]).abs() <= half(&m1), "in, axis {k}: {:?} -> {:?}", centre(&m0), centre(&m1));
        }
        h.wheel_plane(-1.0, egui::Modifiers::CTRL);
        let m2 = h.map(PaneId::CIRCLE);
        assert!((m2.upc[0] / m0.upc[0] - 1.0).abs() < 1e-9, "and back: {} against {}", m2.upc[0], m0.upc[0]);
        for k in 0..2 {
            assert!((centre(&m2)[k] - centre(&m0)[k]).abs() <= half(&m2), "out, axis {k}: {:?} -> {:?}", centre(&m0), centre(&m2));
        }
    }

    /// After a large rectangle (the characteristics now far past the wheel's 400 px gate), Ctrl + wheel and the +
    /// button still zoom in ×1.5: the gate is the round views' only (the controller's ruling on #424).
    #[test]
    fn the_wheel_zooms_in_past_the_gate_after_a_large_rectangle() {
        let mut h = H::new(PaneId::CIRCLE);
        h.with_block(PaneId::CIRCLE);
        let f = h.map(PaneId::CIRCLE).frame;
        assert_zooms_to(&mut h, PaneId::CIRCLE, Rect::from_center_size(f.center() + Vec2::new(-20.0, 12.0), f.size() / 6.0));
        let g = h.app.insts[PaneId::CIRCLE].geom.expect("painted");
        let m0 = h.map(PaneId::CIRCLE);
        assert!(g.char_max * m0.ppu[0].unwrap() * 1.5 >= dg::ZOOM_IN_LIMIT_PX, "the characteristics are past the gate");
        h.wheel_plane(1.0, egui::Modifiers::CTRL);
        let m1 = h.map(PaneId::CIRCLE);
        assert!((m0.upc[0] / m1.upc[0] - 1.5).abs() < 1e-9, "Ctrl + wheel in: {} -> {}", m0.upc[0], m1.upc[0]);
        h.app.diag_cmd(PaneId::CIRCLE, DiagCmd::Zoom(true), Pos2::ZERO);
        h.frame(vec![]);
        let m2 = h.map(PaneId::CIRCLE);
        assert!((m1.upc[0] / m2.upc[0] - 1.5).abs() < 1e-9, "the + button: {} -> {}", m1.upc[0], m2.upc[0]);
    }

    #[test]
    fn a_middle_drag_pans_the_plane_by_the_pointer_delta() {
        let mut h = H::new(PaneId::CIRCLE);
        h.with_locus();
        let cell = dg::cell_px() as f32;
        let at = h.plane_point();
        let v0 = h.app.insts[PaneId::CIRCLE].view;
        // Three cells right and two up, with 3 px to spare that are not a cell.
        let to = at + Vec2::new(3.0 * cell + 3.0, -2.0 * cell);
        h.drag(egui::PointerButton::Middle, at, to, true);
        let v = h.app.insts[PaneId::CIRCLE].view;
        assert_eq!((v.ox - v0.ox, v.oy - v0.oy), (3, -2), "the origin follows the pointer by whole cells");
        assert_eq!(v.z, v0.z);
        assert!(h.app.diag.menu.is_none());
    }

    /// diff-pan (0.9.0 smoke test): after a ×1.6 rectangle on the differential plane (pushed to its lower left), a
    /// middle drag carries the view to the far edge the unzoomed view showed — it stopped at about 16 of 18.
    #[test]
    fn a_zoomed_differential_pans_to_the_unzoomed_far_edge() {
        let pane = PaneId::DIFFERENTIAL;
        let mut h = H::new(pane);
        h.with_block(pane);
        let m0 = h.map(pane);
        let far = world(&m0, m0.frame.right_top());
        let f = m0.frame;
        assert_zooms_to(&mut h, pane, Rect::from_center_size(f.center(), f.size() / 1.6));
        let cell = dg::cell_px() as f32;
        // Drag left (the view goes towards larger Ires) and down, a few cells at a time, far past any limit.
        for _ in 0..12 {
            let at = h.map(pane).frame.center();
            h.drag(egui::PointerButton::Middle, at, at + Vec2::new(-4.0 * cell, 4.0 * cell), true);
        }
        let m1 = h.map(pane);
        let got = world(&m1, m1.frame.right_top());
        let (v, g) = (h.app.insts[pane].view, h.app.insts[pane].geom.expect("painted"));
        assert!(got[0] >= far[0] - 1e-9, "the zoomed view reaches Ires {} of the unzoomed {}: {v:?} spans {:?} frames {:?} {:?}", got[0], far[0], g.pan, m0.frame, m1.frame);
        assert!(got[1] >= far[1] - 1e-9, "and Idiff {} of {}", got[1], far[1]);
    }

    /// diff-pan review (Important 1): after two Ctrl + wheel notches (a round view, z = 2.25, whose nice scale shrank
    /// the cell by more than z) the middle drag still carries the view to the far edges the unzoomed view showed.
    #[test]
    fn a_round_zoomed_differential_pans_to_the_unzoomed_far_edge() {
        let pane = PaneId::DIFFERENTIAL;
        let mut h = H::new(pane);
        h.with_block(pane);
        let m0 = h.map(pane);
        let far = world(&m0, m0.frame.right_top());
        for _ in 0..2 {
            let at = h.map(pane).frame.center();
            let ev = event::wheel(1.0, egui::Modifiers::CTRL);
            h.frame_mod(vec![egui::Event::PointerMoved(at), ev], egui::Modifiers::CTRL);
            h.frame(vec![]);
        }
        let v = h.app.insts[pane].view;
        assert!(v.fit.is_none() && (v.z - 2.25).abs() < 1e-9, "two round steps: {v:?}");
        let m1 = h.map(pane);
        assert!(m0.upc[0] / m1.upc[0] > 2.25 + 1e-9, "the nice scale shrank the cell by more than z: {} -> {}", m0.upc[0], m1.upc[0]);
        let cell = dg::cell_px() as f32;
        for _ in 0..25 {
            let at = h.map(pane).frame.center();
            h.drag(egui::PointerButton::Middle, at, at + Vec2::new(-4.0 * cell, 4.0 * cell), true);
        }
        let m2 = h.map(pane);
        let got = world(&m2, m2.frame.right_top());
        let v = h.app.insts[pane].view;
        assert!(got[0] >= far[0] - 1e-9, "the zoomed view reaches Ires {} of the unzoomed {}: {v:?}", got[0], far[0]);
        assert!(got[1] >= far[1] - 1e-9, "and Idiff {} of {}: {v:?}", got[1], far[1]);
    }

    /// diff-pan re-review (Important 1, round 2): on the circle the power / V / A scale takes its round steps apart from
    /// the Ω one. Three channels on the circle and the shipped block, painted at several sizes and round zooms; where the
    /// power cell shrank more than the Ω cell, the toolbar's pans to the limits bring the farthest edges the unzoomed
    /// view showed back into view on both scales — in some of them only because the power scale set the limit (a limit
    /// from the Ω scale alone would leave power content of the unzoomed view out of reach there).
    #[test]
    fn a_round_zoomed_circle_reaches_the_unzoomed_area_on_both_scales() {
        let pane = PaneId::CIRCLE;
        let paint = |app: &mut App, size: Vec2| {
            let ctx = egui::Context::default();
            for _ in 0..2 {
                let _ = ctx.run(egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)), ..Default::default() }, |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| app.plane_ui(ui, pane));
                });
            }
            app.insts[pane].geom.and_then(|g| g.map).expect("the plane painted")
        };
        let far = |m: &PlaneMap, s: usize| {
            let ppu = m.ppu[s].expect("both scales");
            [f64::from(m.frame.right() - m.origin.x) / ppu, f64::from(m.origin.y - m.frame.top()) / ppu]
        };
        let (mut cases, mut decisive) = (0, 0);
        for (w, hh) in [(300.0, 250.0), (350.0, 370.0), (400.0, 490.0), (500.0, 430.0), (700.0, 560.0), (860.0, 620.0)] {
            for z in [1.5, 2.25, 3.375] {
                let mut app = demo_app();
                let b = app.plane(pane).library.blocks.iter().position(|b| b.id == "Защита генераторов").expect("the shipped block");
                app.plane_mut(pane).block_idx = b;
                app.ensure_block_state(pane);
                for c in &mut app.active_doc_mut().unwrap().chans[..3] {
                    c.on_circle = true;
                }
                let size = Vec2::new(w, hh);
                // The unzoomed view panned to its limits towards the upper right: the farthest it could show there.
                paint(&mut app, size);
                for _ in 0..400 {
                    app.diag_cmd(pane, DiagCmd::Pan(true, -1), Pos2::ZERO);
                    app.diag_cmd(pane, DiagCmd::Pan(false, 1), Pos2::ZERO);
                }
                let m0 = paint(&mut app, size);
                (app.insts[pane].view.ox, app.insts[pane].view.oy) = (0, 0);
                app.insts[pane].view.z = z;
                let m1 = paint(&mut app, size);
                if app.insts[pane].view.z != z || m0.upc[1] / m1.upc[1] <= m0.upc[0] / m1.upc[0] + 1e-9 {
                    continue;
                }
                for _ in 0..400 {
                    app.diag_cmd(pane, DiagCmd::Pan(true, -1), Pos2::ZERO);
                    app.diag_cmd(pane, DiagCmd::Pan(false, 1), Pos2::ZERO);
                }
                let m2 = paint(&mut app, size);
                let v = app.insts[pane].view;
                // The limits from the Ω scale alone, and how far power would reach with them.
                let g = app.insts[pane].geom.expect("painted");
                let sc = v.scale(g.w, g.h, g.max, 1.0);
                let lo = dg::pan_limits(v.z, g.pan, &dg::PlaneScale { upc: [sc.upc[0], 0.0], ..sc }, g.unzoomed);
                let lo = [lo.0, lo.1];
                for s in 0..2 {
                    let (want, got) = (far(&m0, s), far(&m2, s));
                    for k in 0..2 {
                        assert!(got[k] >= want[k] - 1e-9, "{w}×{hh} z {z} scale {s} axis {k}: reaches {} of the unzoomed {}: {v:?}", got[k], want[k]);
                        let pan = [-v.ox, v.oy][k];
                        if s == 1 && got[k] - f64::from(pan - lo[k]) * m2.upc[1] < want[k] - 1e-9 {
                            decisive += 1;
                        }
                    }
                }
                cases += 1;
            }
        }
        assert!(cases >= 6 && decisive >= 4, "views where power stepped more than Ω: {cases}, where it decided the limit: {decisive}");
    }

    /// diff-pan (0.9.0 smoke test): on a narrow plot the edge labels never overlap — a fitted view's long values ran
    /// the left and right Ires labels into each other («Ires: 10.432 nom2.925 nom»).
    #[test]
    fn the_edge_labels_of_a_narrow_plot_do_not_overlap() {
        // Narrow (the Ires pair), and narrow and short (the right / bottom labels against the scale's value too), in a
        // fitted view with long values; and a narrow circle plane with the shipped block in its round view, whose
        // labels and scale value («R: -120000 Ом, -60 МВт») are wider than its grid (review, Minor 1). At 100 % and
        // 165 %.
        let fitted = PlaneView { z: 1.6, ox: -3, oy: 2, fit: Some(dg::Fit { upc: [0.312_345_7, 0.0], mag: 1.6, sub: [0.371, -0.213] }), ..PlaneView::default() };
        let sizes = [
            (PaneId::DIFFERENTIAL, 190.0, 420.0, false),
            (PaneId::DIFFERENTIAL, 260.0, 420.0, false),
            (PaneId::CIRCLE, 230.0, 420.0, false),
            (PaneId::CIRCLE, 330.0, 420.0, false),
            (PaneId::DIFFERENTIAL, 200.0, 190.0, false),
            (PaneId::DIFFERENTIAL, 170.0, 190.0, false),
            (PaneId::CIRCLE, 260.0, 190.0, false),
            (PaneId::CIRCLE, 140.0, 300.0, true),
            (PaneId::CIRCLE, 150.0, 300.0, true),
            (PaneId::CIRCLE, 163.0, 300.0, true),
            (PaneId::CIRCLE, 200.0, 300.0, true),
        ];
        for (dpi, k) in [(96u32, 1.0f32), (158, 1.65)] {
            crate::dpi::set(dpi);
            for (pane, w, h, block) in sizes {
                let (w, h) = (w * k, h * k);
                let mut app = demo_app();
                if block {
                    let b = app.plane(pane).library.blocks.iter().position(|b| b.id == "Защита генераторов").expect("the shipped block");
                    app.plane_mut(pane).block_idx = b;
                    app.ensure_block_state(pane);
                } else {
                    app.insts[pane].view = fitted;
                }
                let ctx = egui::Context::default();
                let out = ctx.run(egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(w, h))), ..Default::default() }, |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| app.plane_ui(ui, pane));
                });
                let boxes: Vec<(String, Rect)> = out
                    .shapes
                    .iter()
                    .filter_map(|c| if let egui::Shape::Text(t) = &c.shape { Some((t.galley.text().to_string(), t.galley.rect.translate(t.pos.to_vec2()))) } else { None })
                    .collect();
                let at = format!("{pane:?} at {w} × {h}, {dpi} dpi");
                assert!(boxes.len() >= 2, "{at}: the labels painted: {boxes:?}");
                // And the texts beside the grid stay inside it across (none cut at the scroll bar or the window's edge).
                let frame = app.insts[pane].geom.and_then(|g| g.map).expect("the plane painted").frame;
                for (t, r) in boxes.iter().filter(|(_, r)| r.max.y > frame.min.y && r.min.y < frame.max.y) {
                    assert!(r.min.x >= frame.min.x - 0.5 && r.max.x <= frame.max.x + 0.5, "{at}: «{t}» {r:?} leaves the grid {frame:?}");
                }
                for (i, (a, ra)) in boxes.iter().enumerate() {
                    for (b, rb) in &boxes[i + 1..] {
                        assert!(!ra.intersects(*rb), "{at}: «{a}» {ra:?} overlaps «{b}» {rb:?}");
                    }
                }
            }
        }
        crate::dpi::set(96);
    }

    #[test]
    fn edge_labels_give_way_in_full_short_hidden_order() {
        let first = Rect::from_min_size(Pos2::new(0.0, 0.0), Vec2::new(100.0, 13.0));
        let at = |x: f32, w: f32| Rect::from_min_size(Pos2::new(x, 0.0), Vec2::new(w, 13.0));
        assert_eq!(edge_fit(&[first], (0.0, 1000.0), at(110.0, 90.0), at(150.0, 50.0), 3.0), EdgeFit::Full);
        assert_eq!(edge_fit(&[first], (0.0, 1000.0), at(102.0, 90.0), at(150.0, 50.0), 3.0), EdgeFit::Short, "2 px is under the gap");
        assert_eq!(edge_fit(&[first], (0.0, 1000.0), at(60.0, 90.0), at(90.0, 50.0), 3.0), EdgeFit::Hidden);
        // Every text placed before counts: one further right takes the short place too.
        let other = at(140.0, 30.0);
        assert_eq!(edge_fit(&[first, other], (0.0, 1000.0), at(150.0, 90.0), at(172.0, 30.0), 3.0), EdgeFit::Hidden);
        assert_eq!(edge_fit(&[first, other], (0.0, 1000.0), at(110.0, 20.0), at(110.0, 10.0), 3.0), EdgeFit::Full);
        // And the grid's width: a text past its right falls back to the short form, then hides.
        assert_eq!(edge_fit(&[], (0.0, 120.0), at(10.0, 150.0), at(10.0, 60.0), 3.0), EdgeFit::Short);
        assert_eq!(edge_fit(&[], (0.0, 120.0), at(10.0, 150.0), at(10.0, 130.0), 3.0), EdgeFit::Hidden);
        assert_eq!(edge_fit(&[], (0.0, 120.0), at(10.0, 110.0), at(10.0, 60.0), 3.0), EdgeFit::Full, "half a point of slack");
    }

    /// A plane laid out in a window `size`, at 100 % on screen, for the extents `max`.
    fn plane_frame(size: Vec2, mut view: PlaneView, max: [f64; 2]) -> PlaneFrame {
        let bars = dg::scroll_range(view.z);
        PlaneFrame::new(Rect::from_min_size(Pos2::ZERO, size), bars, PlaneLayout::new(0, 0), &mut view, max, 0.0, 1.0)
    }

    /// A text measured as if every character were 6 × 13.
    fn six_by_13(t: &str) -> Vec2 {
        Vec2::new(6.0 * t.chars().count() as f32, 13.0)
    }

    /// The box a placed text covers.
    fn label_box(t: &PlacedText) -> Rect {
        t.align.anchor_size(t.at, six_by_13(&t.text))
    }

    /// In a wide window the four edge labels are written in full, in the order right, left, top, bottom, each at its
    /// edge of the grid; the scale box is one cell, a cell in and two up, and its value stands beside it.
    #[test]
    fn the_edge_labels_stand_at_the_edges_of_a_wide_plane() {
        let _g = crate::i18n::isolate();
        assert!(crate::i18n::set_language("en"));
        let f = plane_frame(Vec2::new(900.0, 700.0), PlaneView { ox: 2, oy: -1, ..PlaneView::default() }, [10.0, 0.0]);
        let l = plane_edge_labels(&f, true, six_by_13);
        let (upc, (nx, ny)) = (f.sc.upc[0], f.sc.half_cells);
        let values = [(f64::from(nx) - 2.0) * upc, (f64::from(-nx) - 2.0) * upc, (f64::from(ny) - 1.0) * upc, (f64::from(-ny) - 1.0) * upc];
        assert_eq!(l.edges.len(), 4);
        for (k, (t, v)) in l.edges.iter().zip(values).enumerate() {
            let axis = tr(if k < 2 { "diag-axis-restraint" } else { "diag-axis-diff" });
            assert!(t.text.contains(&axis) && t.text.contains(&fvb_core::views::fmt_g(v)), "{k}: {t:?}, {v}");
        }
        let boxes: Vec<Rect> = l.edges.iter().map(label_box).collect();
        assert_eq!((boxes[0].right(), boxes[0].bottom()), (f.frame.right() - 3.0, f.c.y - 3.0));
        assert_eq!((boxes[1].left(), boxes[1].bottom()), (f.frame.left() + 3.0, f.c.y - 3.0));
        assert_eq!((boxes[2].left(), boxes[2].top()), (f.c.x + 3.0, f.frame.top() + 3.0));
        assert_eq!((boxes[3].left(), boxes[3].bottom()), (f.c.x + 3.0, f.frame.bottom() - 3.0));
        let cell = f.sc.cell_pt;
        assert_eq!(l.cell_box, Rect::from_min_size(Pos2::new(f.frame.left() + cell, f.frame.bottom() - 2.0 * cell), Vec2::splat(cell)));
        let scale = l.scale.expect("the value of a cell");
        assert!(scale.text.contains(&fvb_core::views::fmt_g(upc)), "{scale:?}");
        assert_eq!(scale.at, Pos2::new(l.cell_box.right() + 3.0, l.cell_box.center().y));
    }

    /// Whatever the window's width, the placed texts keep the gap between them and stay inside the grid, and narrowing
    /// it goes from full labels over short ones to hidden ones. The top and bottom labels, the short ones by their own
    /// width, start right of the centre line or as far left of there as they need to end inside the frame.
    #[test]
    fn the_edge_labels_give_way_as_the_plane_narrows() {
        let _g = crate::i18n::isolate();
        let fitted = PlaneView { z: 1.6, ox: -3, oy: 2, fit: Some(dg::Fit { upc: [0.312_345_7, 1234.5], mag: 1.6, sub: [0.371, -0.213] }), ..PlaneView::default() };
        for diff in [true, false] {
            let (mut full, mut short, mut hidden) = (0, 0, 0);
            for w in (130..900).step_by(7) {
                let f = plane_frame(Vec2::new(w as f32, 420.0), fitted, [10.0, 40_000.0]);
                let l = plane_edge_labels(&f, diff, six_by_13);
                let texts = f.edge_texts(diff);
                let boxes: Vec<Rect> = l.edges.iter().chain(&l.scale).map(label_box).collect();
                for (i, a) in boxes.iter().enumerate() {
                    assert!(a.left() >= f.frame.left() - 0.5 && a.right() <= f.frame.right() + 0.5, "{w}: {a:?} leaves {:?}", f.frame);
                    assert!(boxes[i + 1..].iter().all(|b| !a.expand(3.0).intersects(*b)), "{w}: {a:?} in {boxes:?}");
                }
                for t in l.edges.iter().filter(|t| t.at.y != f.c.y - 3.0) {
                    let x = (f.c.x + 3.0).min(f.frame.right() - 3.0 - six_by_13(&t.text).x).max(f.frame.left() + 3.0);
                    assert_eq!(t.at.x, x, "{w}: {t:?}");
                }
                full += l.edges.iter().filter(|t| texts.iter().any(|x| x.0 == t.text)).count();
                short += l.edges.iter().filter(|t| texts.iter().any(|x| x.1 == t.text)).count();
                hidden += 4 - l.edges.len();
            }
            assert!(full > 0 && short > 0 && hidden > 0, "diff {diff}: {full} full, {short} short, {hidden} hidden");
        }
    }

    /// The left and the right label in full 4 px apart are both written in full; 1.5 px apart, under the 3 px gap, the
    /// right one (placed later) gives way to its short form.
    #[test]
    fn the_left_and_right_labels_keep_the_gap() {
        let _g = crate::i18n::isolate();
        let f = plane_frame(Vec2::new(500.0, 420.0), PlaneView::default(), [10.0, 0.0]);
        let texts = f.edge_texts(true);
        for (apart, right) in [(4.0, &texts[0].0), (1.5, &texts[0].1)] {
            let wide = (f.frame.width() - 6.0 - apart) / 2.0;
            let l = plane_edge_labels(&f, true, |t| Vec2::new(if texts[..2].iter().any(|x| x.0 == t) { wide } else { 20.0 }, 13.0));
            assert_eq!((&l.edges[0].text, &l.edges[1].text), (right, &texts[1].0), "{apart} px apart");
        }
    }

    /// A top or bottom label too long for the room right of the centre line moves left to end inside the frame, but no
    /// further than the frame's left.
    #[test]
    fn a_long_top_label_moves_left_into_the_frame() {
        let _g = crate::i18n::isolate();
        let f = plane_frame(Vec2::new(500.0, 420.0), PlaneView::default(), [10.0, 0.0]);
        let room = f.frame.right() - f.c.x;
        // As wide as the room and a half: the label ends 3 px inside the frame's right.
        let l = plane_edge_labels(&f, true, |_| Vec2::new(1.5 * room, 13.0));
        let top = l.edges.iter().find(|t| t.align == egui::Align2::LEFT_TOP).expect("the top label");
        assert_eq!(top.at.x, f.frame.right() - 3.0 - 1.5 * room);
        // As wide as the frame less 4 px: it stops at the frame's left, 3 px in, and ends past the 3 px on the right.
        let l = plane_edge_labels(&f, true, |_| Vec2::new(2.0 * room - 4.0, 13.0));
        let top = l.edges.iter().find(|t| t.align == egui::Align2::LEFT_TOP).expect("the top label");
        assert_eq!(top.at.x, f.frame.left() + 3.0);
        // Wider than the frame: it would start at the frame's left, so nothing fits.
        let l = plane_edge_labels(&f, true, |_| Vec2::new(2.5 * room, 13.0));
        assert_eq!((l.edges, l.scale), (vec![], None));
    }

    /// A plane with no scale (nothing shown): the circle's left edge reads «-0» on both scales, the other three
    /// «0»; the differential plane has no signed zero.
    #[test]
    fn a_plane_without_a_scale_keeps_the_sign_of_its_left_zero() {
        let _g = crate::i18n::isolate();
        assert!(crate::i18n::set_language("en"));
        let f = plane_frame(Vec2::new(900.0, 700.0), PlaneView::default(), [0.0; 2]);
        let shorts = f.edge_texts(false).map(|t| t.1);
        assert_eq!(shorts, [" 0, 0 W", " -0, -0 W", " 0, 0 var", " 0, 0 var"]);
        assert_eq!(f.edge_texts(true).map(|t| t.1), [" 0", " 0", " 0", " 0"]);
    }

    #[test]
    fn a_wheel_over_the_pane_toolbar_reaches_the_plane() {
        let mut h = H::new(PaneId::CIRCLE);
        let at = h.app.insts[PaneId::CIRCLE].toolbar.expect("the circle toolbar drawn").center();
        let ev = event::wheel(1.0, egui::Modifiers::NONE);
        h.frame(vec![egui::Event::PointerMoved(at), ev]);
        h.frame(vec![]);
        assert_eq!(h.app.insts[PaneId::CIRCLE].view.oy, 2, "posted on to the plane");
    }

    #[test]
    fn pair_dialog_opens_on_the_first_channel() {
        let mut h = H::new(PaneId::CIRCLE);
        h.app.diag_cmd(PaneId::CIRCLE, DiagCmd::CreatePairs, Pos2::ZERO);
        let first = doc_chans(h.app.active_doc().unwrap()).into_iter().next().map(|c| c.name);
        let dlg = h.app.diag.pair_dlg.as_ref().unwrap();
        assert!(first.is_some());
        assert_eq!((&dlg.a, &dlg.b), (&first, &first));
    }

    #[test]
    fn differential_starts_in_quadrant_one() {
        let h = H::new(PaneId::DIFFERENTIAL);
        let v = h.app.insts[PaneId::DIFFERENTIAL].view;
        assert!(!v.initial_pending);
        assert!(v.oy > 0 && v.ox < 0, "origin pushed lower-left: {v:?}");
    }

    #[test]
    fn right_click_opens_the_diagram_menus() {
        let mut h = H::new(PaneId::CIRCLE);
        let at = h.plane_point();
        h.right_click(at);
        let m = h.app.diag.menu.expect("the circle menu open");
        assert_eq!((m.win(), m.kind), (Window::Circle, MenuKind::Full));
        let e = h.app.menu_entries(&m);
        assert!(matches!(&e[0], Entry::Sub { label, .. } if label == "Канали"));
        // Escape closes it.
        h.frame(vec![event::key(egui::Key::Escape)]);
        assert!(h.app.diag.menu.is_none());
        // (The vector diagram has none: `diagwin::vector::tests::a_right_click_opens_nothing`.)
    }

    #[test]
    fn menu_commands_toggle_the_options() {
        let mut h = H::new(PaneId::CIRCLE);
        let at = Pos2::ZERO;
        h.app.diag_cmd(PaneId::CIRCLE, DiagCmd::Readout(2), at);
        assert_eq!(h.app.insts[PaneId::CIRCLE].opts.circle_readout, 2);
        h.app.diag_cmd(PaneId::CIRCLE, DiagCmd::Readout(2), at);
        assert_eq!(h.app.insts[PaneId::CIRCLE].opts.circle_readout, 0, "the checked readout turns off");
        let reset = h.app.insts[PaneId::CIRCLE].opts.circle_show_reset;
        h.app.diag_cmd(PaneId::CIRCLE, DiagCmd::ShowReset, at);
        assert_eq!(h.app.insts[PaneId::CIRCLE].opts.circle_show_reset, !reset);
        // Circle «Показати всі»: only Ohm / VA channels (the demo has A / V).
        h.app.diag_cmd(PaneId::CIRCLE, DiagCmd::ShowAll(true), at);
        assert!(h.app.active_doc().unwrap().chans.iter().all(|c| !c.on_circle));
        h.app.diag_cmd(PaneId::VECTOR, DiagCmd::ShowAll(false), at);
        assert!(h.app.active_doc().unwrap().chans.iter().all(|c| !c.on_vector));
        h.app.diag_cmd(PaneId::VECTOR, DiagCmd::ToggleChan(0), at);
        assert!(h.app.active_doc().unwrap().chans[0].on_vector);
    }

    #[test]
    fn rx_pairs_draw_as_loci_and_extend_the_ohm_scale() {
        let mut h = H::new(PaneId::CIRCLE);
        let names: Vec<String> = h.app.active_doc().unwrap().osc.analog.iter().map(|c| c.id.clone()).collect();
        h.app.diag_cmd(PaneId::CIRCLE, DiagCmd::CreatePairs, Pos2::ZERO);
        let dlg = h.app.diag.pair_dlg.as_mut().expect("pair dialog");
        assert!(!dlg.diff);
        dlg.pairs.push(ChanPair::new(names[0].clone(), names[1].clone()));
        let pairs = dlg.pairs.clone();
        h.app.diag.pair_dlg = None;
        h.app.active_doc_mut().unwrap().rx_pairs = pairs;
        let d = h.app.active_doc().unwrap();
        let loci = plane_loci(Shown::record(d, Pane::Circle), false, false);
        let l = loci.iter().find(|l| l.name == format!("{} {}", names[0], names[1])).expect("R X locus");
        assert!(!l.power && !l.pts.is_empty());
        h.idle(2);
        assert!(h.app.insts[PaneId::CIRCLE].geom.unwrap().max[0] > 0.0);
        // Disabled from the «Канали» submenu: gone.
        h.app.diag_cmd(PaneId::CIRCLE, DiagCmd::TogglePair(0), Pos2::ZERO);
        let label = format!("{} {}", names[0], names[1]);
        assert!(plane_loci(Shown::record(h.app.active_doc().unwrap(), Pane::Circle), false, false).iter().all(|l| l.name != label));
    }

    /// A formula channel is listed on the circle pane by its unit like any
    /// other: none → not listed.
    /// The frequency diagram lists every analog-kind channel not pending a
    /// merge, formula channels included; its flag
    /// round-trips through the formula channel.
    #[test]
    fn formula_channels_reach_the_frequency_diagram() {
        let ch = |pending: bool| DChan { name: "F".into(), unit: String::new(), shown: Default::default(), color: Color32::RED, analog: None, computed: Some(0), pending };
        assert!(listed(Window::Freq, &ch(false)));
        assert!(!listed(Window::Freq, &ch(true)), "pending a merge");
        let mut app = demo_app();
        let d = app.active_doc_mut().unwrap();
        d.computed.push(crate::app::Computed::new("F".into(), "Ua".into(), vec![0.0; d.osc.sample_count()], Color32::RED));
        let idx = d.chans.len();
        let chans = doc_chans(d);
        set_chan_flag(d, Window::Freq, &chans[idx], true);
        assert!(d.computed[0].on_freq);
        let chans = doc_chans(d);
        assert!(chan_flag(d, Window::Freq, &chans[idx]));
    }

    #[test]
    fn unitless_formula_channels_are_not_circle_channels() {
        let mk = |unit: &str| DChan { name: "Z".into(), unit: unit.into(), shown: Default::default(), color: Color32::RED, analog: None, computed: Some(0), pending: false };
        assert!(!listed(Window::Circle, &mk("")));
        assert!(listed(Window::Circle, &mk("Ohm")) && listed(Window::Circle, &mk("VA")));
    }

    /// The circle range: N..=len, both bounds
    /// raised to N and capped at the sample count; points past the values
    /// or non-finite are the origin; R/X pairs get no cursor marks.
    #[test]
    fn circle_range_and_points_follow_n_and_the_sample_count() {
        let mut h = H::new(PaneId::CIRCLE);
        let d = h.app.active_doc_mut().unwrap();
        let (len, n) = (d.osc.sample_count(), d.osc.samples_per_cycle());
        let k = |d: &Doc| (d.main_cursor, d.aux_cursor);
        assert_eq!(circle_range(d, false, k(d)), n..=len);
        (d.main_cursor, d.aux_cursor) = (len + 50, 1);
        assert_eq!(circle_range(d, true, k(d)), n..=len, "both bounds ≥ N, ≤ len");
        // The differential's scale range is not raised to N.
        assert_eq!(diff_scale_range(d, true, k(d)), 1..=len);
        (d.main_cursor, d.aux_cursor) = (3, 1);
        assert_eq!((diff_scale_range(d, true, k(d)), circle_range(d, true, k(d))), (1..=3, n..=n));
        assert_eq!(diff_scale_range(d, false, k(d)), n..=len);
        assert_eq!(finite_or_origin([f64::NAN, 1.0]), [0.0, 0.0]);
        let names: Vec<String> = d.osc.analog.iter().take(2).map(|c| c.id.clone()).collect();
        d.rx_pairs.push(crate::diagram::ChanPair::new(names[0].clone(), names[1].clone()));
        let loci = plane_loci(Shown::record(d, Pane::Circle), false, false);
        let pair = loci.last().unwrap();
        assert!(!pair.markers && !pair.power);
        assert_eq!(pair.unit, d.osc.analog[0].shown_unit(), "the R channel's unit");
        assert_eq!(pair.pts.last(), Some(&[0.0, 0.0]));
    }

    /// A «P» record switched to secondary is drawn in secondary values on the
    /// diagrams too: the phasor cache and the channel math carry k — and
    /// every sample is read through it before it is summed (#60), so the
    /// phasor, the RMS, the first harmonic and the spectrum are sums of
    /// `x·k`, not `k` times a sum of `x` (the two differ in the last bits).
    #[test]
    fn diagrams_carry_the_display_factor() {
        use fvb_core::signal::{phasor_at, rms_at, spectrum};
        let mut h = H::new(PaneId::CIRCLE);
        let d = h.app.active_doc_mut().unwrap();
        (d.osc.analog[0].primary, d.osc.analog[0].secondary, d.osc.analog[0].is_primary) = (1234.0, 1.0, true);
        // Synthetic values whose per-sample and after-the-sum orders give different bits.
        let mut z: u64 = 0x2545_f491_4f6c_dd1d;
        for v in d.osc.analog[0].samples.iter_mut() {
            z ^= z << 13;
            z ^= z >> 7;
            z ^= z << 17;
            *v = 1000.0 + (z % 1_000_000) as f64 * 0.37;
        }
        d.chans[0].on_circle = true;
        d.recompute(false);
        let n = d.osc.samples_per_cycle().max(2);
        let k = d.osc.sample_count() - 1;
        assert_eq!(d.shown_k(0), 1.0 / 1234.0);
        let kf = 1.0 / 1234.0;
        let scaled: Vec<f64> = d.osc.analog[0].samples.iter().map(|v| v * kf).collect();
        let (per_sample, after) = (phasor_at(&scaled, k, n), phasor_at(&d.osc.analog[0].samples, k, n) * kf);
        assert_ne!(per_sample, after, "the synthetic record tells the two orders apart");
        assert_eq!(d.analysis.phasors[0][k], per_sample, "the phasor cache sums the scaled samples");
        assert_eq!(d.rms_at(0, k).to_bits(), rms_at(&scaled, k, n).to_bits());
        assert_eq!(d.stat_rms(0, k).to_bits(), rms_at(&scaled, k, n).to_bits());
        assert_eq!(d.harmonic_at(0, k).to_bits(), per_sample.norm().to_bits());
        assert_eq!(spectrum(d.shown_samples(0), k, n, 2, 6, 1.0), spectrum(&scaled, k, n, 2, 6, 1.0));
        let id = d.osc.analog[0].id.clone();
        // The point of sample k: the range's end is one past it.
        let at = |d: &Doc| {
            let pts = plane_loci(Shown::record(d, Pane::Circle), false, false).into_iter().find(|l| l.name == id).unwrap().pts;
            assert_eq!(pts.last(), Some(&[0.0, 0.0]), "the locus ends at the origin");
            pts[pts.len() - 2]
        };
        assert_eq!(at(d), [per_sample.re, per_sample.im]);
        d.chans[0].primary = true;
        d.recompute(true);
        let raw = phasor_at(&d.osc.analog[0].samples, k, n);
        assert_eq!(at(d), [raw.re, raw.im], "shown primary: the stored values");
        d.chans[0].adc_counts = true;
        assert_eq!(d.shown_k(0), 1.0, "ADC codes are taken as is");
    }

    /// With «Видалити постійну складову» the accessor returns `x·k − dc·k` (negated by «Інвертувати»),
    /// not `(x − dc)·k`: the sums read the former.
    #[test]
    fn remove_dc_follows_the_accessors_order() {
        use fvb_core::signal::{phasor_at, rms_at};
        let mut h = H::new(PaneId::CIRCLE);
        let d = h.app.active_doc_mut().unwrap();
        (d.osc.analog[0].primary, d.osc.analog[0].secondary, d.osc.analog[0].is_primary) = (1234.0, 1.0, true);
        let mut z: u64 = 0x9e37_79b9_7f4a_7c15;
        for v in d.osc.analog[0].samples.iter_mut() {
            z ^= z << 13;
            z ^= z >> 7;
            z ^= z << 17;
            *v = 700.0 + (z % 900_000) as f64 * 0.013;
        }
        d.chans[0].remove_dc = true;
        d.chans[0].invert = true;
        d.recompute(false);
        let n = d.osc.samples_per_cycle().max(2);
        let k = 1.0 / 1234.0;
        let dc = crate::app::whole_period_mean(&d.osc.analog[0].samples, n);
        let want: Vec<f64> = d.osc.analog[0].samples.iter().map(|x| -(x * k - dc * k)).collect();
        let other: Vec<f64> = d.osc.analog[0].samples.iter().map(|x| -((x - dc) * k)).collect();
        assert_ne!(want, other, "the synthetic record tells the two orders apart");
        let i = d.osc.sample_count() - 1;
        assert_eq!(d.shown_samples(0), &want[..]);
        assert_eq!(d.analysis.phasors[0][i], phasor_at(&want, i, n));
        assert_eq!(d.stat_rms(0, i).to_bits(), rms_at(&want, i, n).to_bits());
    }

    #[test]
    fn frequency_settings_dialog_edits_a_copy_until_ok() {
        let mut h = H::new(PaneId::VECTOR);
        assert!(h.app.insts[PaneId::FREQUENCY].opts.freq_percent, "percent is the default");
        h.app.diag_cmd(PaneId::FREQUENCY, DiagCmd::FreqSettings, Pos2::ZERO);
        h.app.diag.freq_dlg.as_mut().unwrap().percent = false;
        h.frame(vec![]);
        assert!(h.app.diag.freq_dlg.is_some() && h.app.insts[PaneId::FREQUENCY].opts.freq_percent, "not applied before OK");
        let dlg = h.app.diag.freq_dlg.take().unwrap();
        h.app.apply_freq_dialog(FreqDialog { periods: "0".into(), ..dlg });
        let o = &h.app.active_doc().unwrap().osc;
        let max = o.sample_count() / (o.rate_r as usize / o.line_freq as usize);
        assert_eq!(h.app.dlg.alerts.front().map(|a| a.0.as_str()), Some(format!("Введіть ціле число від 1 до {max}.").as_str()), "the record's whole periods");
        assert!(h.app.diag.freq_dlg.is_some() && h.app.insts[PaneId::FREQUENCY].opts.freq_percent, "kept, nothing applied");
        let dlg = h.app.diag.freq_dlg.take().unwrap();
        h.app.apply_freq_dialog(FreqDialog { periods: "2".into(), harmonics: "20".into(), ..dlg });
        assert!(!h.app.insts[PaneId::FREQUENCY].opts.freq_percent);
        assert_eq!((h.app.insts[PaneId::FREQUENCY].opts.freq_periods, h.app.insts[PaneId::FREQUENCY].opts.freq_harmonics), (2, 20));
        // Opened in absolute mode: the two radios greyed.
        h.app.diag_cmd(PaneId::FREQUENCY, DiagCmd::FreqSettings, Pos2::ZERO);
        assert!(!h.app.diag.freq_dlg.as_ref().unwrap().radios_on);
    }

    /// The frequency dialog's checks: a scanf-style int parse, then the two ranges.
    #[test]
    fn frequency_dialog_exchange_checks_both_fields() {
        assert_eq!(freq_dialog_exchange(" 3 ", "+30", 1000, 1000.0, 50.0), Ok((3, 30)));
        assert_eq!(freq_dialog_exchange("2.5", "1", 1000, 1000.0, 50.0), Ok((2, 1)), "scanf %d stops at the point");
        assert_eq!(freq_dialog_exchange(".5", "1", 1000, 1000.0, 50.0), Err("Введіть ціле число.".into()));
        assert_eq!(freq_dialog_exchange("51", "1", 1000, 1000.0, 50.0), Err("Введіть ціле число від 1 до 50.".into()));
        assert_eq!(freq_dialog_exchange("2", "21", 1000, 1000.0, 50.0), Err("Введіть ціле число від 1 до 20.".into()), "trunc(10) × 2 periods");
        assert_eq!(freq_dialog_exchange("x", "x", 1000, 1000.0, 50.0), Err("Введіть ціле число.".into()), "the first failure");
    }

    /// Records whose units carry SI prefixes and Cyrillic letters («кВ»,
    /// «кА») — as the user's: units are normalised on load, so
    /// these channels are listed on the vector diagram, «Приховати всі» can be
    /// undone with «Показати всі» or a tick, the channel menu's vector item and the
    /// channel dialog's vector column are enabled; a Latin «B» stays ineligible.
    #[test]
    fn prefixed_cyrillic_units_reach_the_vector_diagram() {
        use crate::app::{ChanKey, Doc};
        use crate::chansel::ChanFlag;
        let cfg = include_str!("../../../assets/demo/demo_fault.uk.cfg")
            .replacen(",,V,", ",,кВ,", 2)
            .replacen(",,V,", ",,B,", 1)
            .replace(",,A,", ",,кА,");
        let osc = fvb_core::comtrade::parse(&cfg, include_bytes!("../../../assets/demo/demo_fault.uk.dat")).unwrap();
        assert_eq!((osc.analog[0].unit.as_str(), osc.analog[0].unit_mult), ("V", 1000.0));
        assert_eq!(osc.analog[3].raw_unit, "кА");
        assert_eq!(osc.analog[2].unit, "B", "a Latin B is no volt");
        let mut app = App::new();
        let mut doc = Doc::new(osc, "units".into());
        for c in &mut doc.chans {
            c.on_vector = true;
        }
        app.add_doc(doc);
        app.refresh_blocks();
        let names = |app: &App| -> Vec<String> {
            app.menu_chans(PaneId::VECTOR).into_iter().map(|c| c.name).collect()
        };
        assert_eq!(names(&app), ["Ua", "Ub", "Ia", "Ib", "Ic"]);
        let on = |app: &App| app.active_doc().unwrap().chans.iter().map(|c| c.on_vector).collect::<Vec<_>>();
        assert_eq!(on(&app), [true, true, false, true, true, true], "the ineligible channel is cleared on attach");
        let at = Pos2::ZERO;
        app.diag_cmd(PaneId::VECTOR, DiagCmd::ShowAll(false), at);
        assert!(on(&app).iter().all(|v| !v));
        assert!(app.active_doc().unwrap().set.modified);
        app.diag_cmd(PaneId::VECTOR, DiagCmd::ShowAll(true), at);
        assert_eq!(on(&app), [true, true, false, true, true, true], "«Показати всі» brings them back");
        app.diag_cmd(PaneId::VECTOR, DiagCmd::ToggleChan(3), at);
        app.diag_cmd(PaneId::VECTOR, DiagCmd::ToggleChan(3), at);
        assert!(on(&app)[3], "a tick in the list brings one back");
        // The channel menu's vector item on a «кА» channel, the channel dialog's vector column.
        let d = app.active_doc_mut().unwrap();
        d.selection = [ChanKey::Analog(3)].into_iter().collect();
        assert!(d.flag_state(ChanFlag::OnVector).enabled);
        assert!(!d.flag_state(ChanFlag::OnCircle).enabled, "no power or impedance unit");
        assert!(crate::chandlg::cell(d, ChanKey::Analog(3), 3).is_some());
        assert!(crate::chandlg::cell(d, ChanKey::Analog(2), 3).is_none());
        // Values are in base units: kV scaled by 1000.
        let raw = fvb_core::comtrade::parse(include_str!("../../../assets/demo/demo_fault.uk.cfg"), include_bytes!("../../../assets/demo/demo_fault.uk.dat")).unwrap();
        assert!((d.osc.analog[1].samples[1] - 1000.0 * raw.analog[1].samples[1]).abs() < 1e-6);
    }

    /// #141 (a zoomed differential plane): the plane windows' scroll bars are 16 / 20 / 25 px at 100 /
    /// 125 / 150 % — the system metric less one (the lanes' are 17 / 21 / 26), not the 100 % width scaled.
    #[test]
    fn the_plane_scroll_bars_follow_the_system_metric() {
        for (dpi, w) in [(96, 16.0), (120, 20.0), (144, 25.0), (168, 29.0), (192, 33.0)] {
            crate::dpi::set(dpi);
            assert_eq!(scroll_w(), w, "{dpi}");
        }
        crate::dpi::set(96);
    }

    /// #93 at the diagram's wiring: a constant channel's window gives a magnitude, and with it every «%» label
    /// reads 0; a magnitude of 0 (the wiring dropped) would print the noise.
    #[test]
    fn a_constant_channel_prints_zero_percent_labels() {
        let mut app = demo_app();
        let d = app.active_doc_mut().unwrap();
        let n = d.osc.samples_per_cycle().max(2);
        let len = d.osc.analog[0].samples.len();
        d.osc.analog[0].samples = vec![220.5; len];
        d.recompute(false);
        let d = app.active_doc().unwrap();
        let (pos, periods, k_max) = (len - 1, 1usize, 5usize);
        let samples = d.shown_samples(0);
        let sp = freq_bins(d, samples, Some(ChanKey::Analog(0)), d.osc.analog[0].own_rate, pos, periods, k_max);
        let magnitude = freq_magnitude(samples, pos, n, periods);
        assert!(magnitude > 200.0, "the window's magnitude is the level");
        let labels = |m: f64| -> Vec<String> { sp.iter().enumerate().map(|(k, &v)| fvb_core::views::freq_label(fvb_core::views::percent_bar_value(v, sp[periods], k == periods, m)).trim().to_string()).collect() };
        assert_eq!(labels(magnitude), vec!["0"; k_max + 1]);
        assert_ne!(labels(0.0), vec!["0"; k_max + 1], "without the magnitude the noise is printed");
    }
    /// One plane scroll bar driven frame by frame over a fixed track (range 0..5000, page 5000, as a plane
    /// zoomed twice): what each frame returned and the shapes it painted.
    struct Bar {
        ctx: egui::Context,
        t: f64,
        horizontal: bool,
        pos: i32,
        /// The time one frame takes.
        dt: f64,
    }

    impl Bar {
        fn new(horizontal: bool, pos: i32) -> Bar {
            Bar { ctx: egui::Context::default(), t: 0.0, horizontal, pos, dt: 0.05 }
        }

        /// The bar's track: 16 px thick, 300 px long.
        fn track(&self) -> Rect {
            if self.horizontal {
                Rect::from_min_size(Pos2::new(100.0, 500.0), Vec2::new(300.0, 16.0))
            } else {
                Rect::from_min_size(Pos2::new(400.0, 100.0), Vec2::new(16.0, 300.0))
            }
        }

        fn frame(&mut self, events: Vec<egui::Event>) -> (Option<i32>, Vec<egui::epaint::ClippedShape>) {
            self.t += self.dt;
            let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0))), time: Some(self.t), events, ..Default::default() };
            let (track, horizontal, pos) = (self.track(), self.horizontal, self.pos);
            let mut got = None;
            let out = self.ctx.run(raw, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| got = scrollbar(ui, track, horizontal, pos, 5000, 5000, "bar"));
            });
            (got, out.shapes)
        }

        fn at(&self, along: f32) -> Pos2 {
            let t = self.track();
            if self.horizontal {
                Pos2::new(t.left() + along, t.center().y)
            } else {
                Pos2::new(t.center().x, t.top() + along)
            }
        }

        fn hover(&mut self, along: f32) -> Vec<egui::epaint::ClippedShape> {
            let at = self.at(along);
            self.frame(vec![egui::Event::PointerMoved(at)]);
            self.frame(vec![]).1
        }

        fn right_click(&mut self, along: f32) {
            let at = self.at(along);
            let ev = |pressed| event::button(at, egui::PointerButton::Secondary, pressed);
            // The bar is laid out once before the pointer can hit it.
            self.frame(vec![]);
            self.frame(vec![egui::Event::PointerMoved(at)]);
            self.frame(vec![ev(true)]);
            self.frame(vec![ev(false)]);
            self.frame(vec![]);
        }

        /// Picks the menu's `n`th selectable item by the keys (↓ n + 1 times, Enter).
        fn pick(&mut self, n: usize) -> Option<i32> {
            let key = |key| event::key(key);
            for _ in 0..=n {
                self.frame(vec![key(egui::Key::ArrowDown)]);
            }
            self.frame(vec![key(egui::Key::Enter)]).0
        }
    }

    fn texts(shapes: &[egui::epaint::ClippedShape]) -> Vec<String> {
        shapes.iter().filter_map(|c| if let egui::Shape::Text(t) = &c.shape { Some(t.galley.text().to_string()) } else { None }).collect()
    }

    /// The little triangles of a bar's end buttons (the thumb's gray, 133).
    fn arrows(shapes: &[egui::epaint::ClippedShape]) -> usize {
        shapes.iter().filter(|c| matches!(&c.shape, egui::Shape::Path(p) if p.fill == crate::theme::SCROLL_THUMB)).count()
    }

    /// #227: the planes' scroll bars show their arrows while the pointer is over them, as the
    /// oscillogram's bars and Windows 11's do, and not otherwise.
    #[test]
    fn a_plane_scroll_bar_shows_its_arrows_under_the_pointer() {
        for horizontal in [false, true] {
            let mut bar = Bar::new(horizontal, 2500);
            let (_, idle) = bar.frame(vec![]);
            assert_eq!(arrows(&idle), 0, "idle, horizontal {horizontal}");
            assert_eq!(arrows(&bar.hover(150.0)), 2, "the pointer over the thumb, horizontal {horizontal}");
            assert_eq!(arrows(&bar.hover(5.0)), 2, "over an arrow, horizontal {horizontal}");
            let away = bar.frame(vec![egui::Event::PointerMoved(Pos2::new(5.0, 5.0))]).1;
            let away = if arrows(&away) == 0 { away } else { bar.frame(vec![]).1 };
            assert_eq!(arrows(&away), 0, "away again, horizontal {horizontal}");
        }
    }

    /// #227: a right-click on a plane's scroll bar opens the system's scroll-bar menu, its items in the
    /// system's order with its rules (Windows' own resource: Scroll Here, the two ends, the two pages, the two
    /// lines), here in Ukrainian (the language the tests run in).
    #[test]
    fn a_right_click_on_a_plane_scroll_bar_opens_the_systems_menu() {
        let vertical = ["Прокрутити сюди", "Угору", "Униз", "Сторінка вгору", "Сторінка вниз", "Прокрутити вгору", "Прокрутити вниз"];
        let horizontal = ["Прокрутити сюди", "До лівого краю", "До правого краю", "Сторінка ліворуч", "Сторінка праворуч", "Прокрутити ліворуч", "Прокрутити праворуч"];
        for (h, names) in [(false, vertical), (true, horizontal)] {
            let mut bar = Bar::new(h, 2500);
            bar.right_click(150.0);
            let shown = texts(&bar.frame(vec![]).1);
            assert_eq!(shown, names, "horizontal {h}");
            // Its press and release in one pass (an outside window's input): the menu all the same.
            let mut bar = Bar::new(h, 2500);
            let at = bar.at(150.0);
            let ev = |pressed| event::button(at, egui::PointerButton::Secondary, pressed);
            bar.frame(vec![]);
            bar.frame(vec![egui::Event::PointerMoved(at)]);
            bar.frame(vec![ev(true), ev(false)]);
            let shown = texts(&bar.frame(vec![]).1);
            assert_eq!(shown, names, "one pass, horizontal {h}");
        }
    }

    /// #227: each item does what the view's handlers do: Scroll Here puts the thumb's
    /// middle where the click was (the drag's rule), both ends send nPos 0 so both go to 0, the pages and the
    /// lines step ±100 as a click on the track.
    #[test]
    fn the_items_of_a_plane_scroll_bars_menu_scroll_as_the_handlers_do() {
        for horizontal in [false, true] {
            let picks: Vec<Option<i32>> = (0..7)
                .map(|n| {
                    let mut bar = Bar::new(horizontal, 3000);
                    bar.right_click(166.0);
                    bar.pick(n)
                })
                .collect();
            // 300 px less two 16 px arrows is 268, the thumb 134 of it: the click 166 from the track's start is
            // 150 past the first arrow, 83 from the thumb's start when the thumb is centred on it: 5000 · 83 / 134.
            assert_eq!(picks, [Some(3097), Some(0), Some(0), Some(2900), Some(3100), Some(2900), Some(3100)], "horizontal {horizontal}");
        }
    }
    /// The left button pressed at `along` the bar, the pointer already there.
    fn press(bar: &mut Bar, along: f32) -> Option<i32> {
        let at = bar.at(along);
        let ev = |pressed| event::primary(at, pressed);
        bar.frame(vec![egui::Event::PointerMoved(at)]);
        bar.frame(vec![]);
        bar.frame(vec![ev(true)]).0
    }

    fn release(bar: &mut Bar, along: f32) {
        let at = bar.at(along);
        bar.frame(vec![event::primary(at, false)]);
    }

    /// Runs `secs` of frames with the button held, feeding every position the bar returns back to it;
    /// the seconds since the press of each one.
    fn hold(bar: &mut Bar, secs: f64) -> Vec<(f64, i32)> {
        let t0 = bar.t;
        let mut got = Vec::new();
        while bar.t - t0 < secs {
            if let Some(p) = bar.frame(vec![]).0 {
                bar.pos = p;
                got.push((bar.t - t0, p));
            }
        }
        got
    }

    /// #282: an arrow or the track acts at once on the
    /// press, not on the release, and repeats while the button stays down, the first time 0.4 s after the press
    /// and then every 62.5 ms (the system's 50 ms on a 15.6 ms timer).
    #[test]
    fn holding_a_plane_scroll_bars_arrow_repeats() {
        for horizontal in [false, true] {
            let mut bar = Bar::new(horizontal, 2500);
            bar.dt = 0.004;
            // The press on the forward arrow's room (the last 16 px of the 300).
            let first = press(&mut bar, 295.0);
            assert_eq!(first, Some(2600), "the press steps at once, horizontal {horizontal}");
            bar.pos = 2600;
            let got = hold(&mut bar, 1.5);
            let at: Vec<f64> = got.iter().map(|g| g.0).collect();
            assert!(at[0] > 0.395 && at[0] < 0.42, "the first repeat after 0.4 s: {at:?}");
            let gaps: Vec<f64> = at.windows(2).map(|w| w[1] - w[0]).collect();
            assert!(gaps.iter().all(|g| (0.059..0.0675).contains(g)), "then every 62.5 ms on the grid, not 50: {gaps:?}");
            assert!((16..=18).contains(&got.len()), "{} repeats in 1.5 s", got.len());
            release(&mut bar, 295.0);
            assert!(hold(&mut bar, 0.5).is_empty(), "released, it stops");
        }
    }

    /// #314 (the software runner draws about 7 frames a second): a slow frame does not lose the repeats that
    /// fell due in it; the position after 1.5 s of a held arrow is the same at 7 frames a second as at 250.
    #[test]
    fn a_held_plane_scroll_bars_arrow_keeps_its_cadence_on_slow_frames() {
        let steps = |dt: f64| {
            let mut bar = Bar::new(false, 2500);
            bar.dt = dt;
            press(&mut bar, 295.0);
            bar.pos = 2600;
            hold(&mut bar, 1.5);
            (bar.pos - 2500) / 100
        };
        let fast = steps(0.004);
        let slow = steps(0.14);
        assert!((fast - slow).abs() <= 1, "steps in 1.5 s: {fast} at 250 frames a second, {slow} at 7");
    }

    /// A stall (one frame of 3 s) takes at most SCROLL_REPEAT_MAX repeats on an arrow, and on the track stops with the
    /// thumb under the pointer, as a single step does (a coalesced system timer takes one step after a stall).
    #[test]
    fn a_long_frame_does_not_run_a_held_plane_scroll_bar_past_its_cap_or_the_pointer() {
        for along in [295.0, 250.0] {
            let mut bar = Bar::new(false, 2500);
            bar.dt = 0.016;
            press(&mut bar, along);
            bar.pos = 2600;
            hold(&mut bar, 0.6);
            let before = bar.pos;
            bar.dt = 3.0;
            if let Some(p) = bar.frame(vec![]).0 {
                bar.pos = p;
            }
            let moved = (bar.pos - before) / 100;
            if along > 290.0 {
                assert!((0..=4).contains(&moved), "the arrow took {moved} steps in one long frame");
            } else {
                // The thumb ends under the pointer (the paging test: 3731 to 3900), never at the range's end.
                assert!(bar.pos < 3900 && moved <= 4, "the track went to {} ({moved} steps)", bar.pos);
            }
        }
    }

    /// #282: the track repeats only while the thumb is short of the pointer, and a press on it is not
    /// a thumb drag, whatever the pointer then does.
    #[test]
    fn holding_a_plane_scroll_bars_track_pages_up_to_the_pointer() {
        for horizontal in [false, true] {
            let mut bar = Bar::new(horizontal, 2500);
            bar.dt = 0.016;
            // 300 px less two 16 px arrows is 268, the thumb 134 of it: along 250 is 234 into the track, under
            // the thumb once it starts past 100: from a position of 5000 · 100 / 134 = 3731 on.
            let first = press(&mut bar, 250.0);
            assert_eq!(first, Some(2600), "horizontal {horizontal}");
            bar.pos = 2600;
            let got = hold(&mut bar, 6.0);
            let last = got.last().expect("it repeats").1;
            assert!((3731..3900).contains(&last), "paging stopped with the thumb under the pointer: {last}");
            // Pointer moves far along the bar while it is still held: no drag.
            let away = bar.at(40.0);
            let pos = bar.pos;
            bar.frame(vec![egui::Event::PointerMoved(away)]);
            bar.frame(vec![egui::Event::PointerMoved(bar.at(30.0))]);
            let moved = bar.frame(vec![egui::Event::PointerMoved(bar.at(20.0))]).0;
            assert_eq!(moved, None, "a press on the track is not a drag (was {pos})");
        }
    }

    /// #279: the thumb's first row is the pixel below the position's exact place, not the nearest (ten
    /// steps of a system thumb on a zoomed plane, its first body rows (the thumb's own first row, the paler end, is
    /// one above): 535, 538, 540, 542, 544, 546, 548, 550, 552, 554).
    #[test]
    fn a_plane_scroll_bars_thumb_starts_on_the_whole_pixel_below() {
        for (pos, row) in [(3500, 209.0), (3800, 217.0), (4700, 241.0)] {
            // 300 less two 16 px arrows is 268, the thumb 134 of it, 134 px to travel over 5000: 93.8, 101.8, 125.96 px.
            let mut bar = Bar::new(false, pos);
            let (_, shapes) = bar.frame(vec![]);
            // The thumb's first row is its rounded end's (147), then the body (133).
            let top = shapes
                .iter()
                .filter_map(|c| match &c.shape {
                    egui::Shape::Rect(r) if r.fill == crate::theme::SCROLL_THUMB || r.fill == crate::theme::SCROLL_THUMB_END => Some(r.rect.top()),
                    _ => None,
                })
                .reduce(f32::min);
            assert_eq!(top, Some(row), "position {pos}");
        }
    }

    /// #312: a plane bar's thumb, idle or under the pointer, is as many rows as the whole part of its exact
    /// length, the first row the whole pixel below its place and the first and last of them the thumb's rounded
    /// ends (a 241 px bar, 209 between the arrows, a page of 2963 of 7036 + 2963: 61 rows, from 534 to 594 where
    /// an earlier version drew 535 to 594).
    #[test]
    fn a_plane_scroll_bars_thumb_is_the_floor_of_its_length_from_the_floor_of_its_place() {
        let track = Rect::from_min_size(Pos2::new(1235.0, 445.0), Vec2::new(16.0, 241.0));
        let rows = |hover: bool| -> (f32, f32) {
            let ctx = egui::Context::default();
            let mut shapes = Vec::new();
            for (k, t) in [0.0f64, 0.05, 0.1].into_iter().enumerate() {
                let moved = if hover && k > 0 { vec![egui::Event::PointerMoved(Pos2::new(1243.0, 560.0))] } else { vec![] };
                let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1400.0, 800.0))), time: Some(t), events: moved, ..Default::default() };
                shapes = ctx.run(raw, |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        scrollbar(ui, track, false, 3518, 2963, 7037, "bar");
                    });
                })
                .shapes;
            }
            let ink: Vec<Rect> = shapes
                .iter()
                .filter_map(|c| match &c.shape {
                    egui::Shape::Rect(r) if r.rect.width() < 8.0 && r.rect.height() > 0.5 && r.rect.min.x > 1235.5 && r.rect.max.y < 686.0 => Some(r.rect),
                    _ => None,
                })
                .collect();
            let top = ink.iter().map(|r| r.top()).fold(f32::MAX, f32::min);
            let bottom = ink.iter().map(|r| r.bottom()).fold(f32::MIN, f32::max);
            (top, bottom)
        };
        // The place: 16 + floor((209 - 61.93) * 3518 / 7037 = 73.5) = 89 from the bar's top, 445 + 89 = 534.
        for hover in [false, true] {
            let (top, bottom) = rows(hover);
            assert_eq!((top, bottom - top), (534.0, 61.0), "hover {hover}");
        }
    }

    /// A press on a menu or dropdown lying over a plane's bar is the popup's, not the bar's.
    #[test]
    fn a_press_on_a_popup_over_a_plane_scroll_bar_does_not_step_it() {
        let mut bar = Bar::new(false, 2500);
        let at = bar.at(250.0);
        let track = bar.track();
        let ev = |pressed| event::primary(at, pressed);
        let run = |bar: &mut Bar, events: Vec<egui::Event>| {
            bar.t += bar.dt;
            let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0))), time: Some(bar.t), events, ..Default::default() };
            let (pos, horizontal) = (bar.pos, bar.horizontal);
            let mut got = None;
            let _ = bar.ctx.run(raw, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| got = scrollbar(ui, track, horizontal, pos, 5000, 5000, "bar"));
                egui::Area::new(egui::Id::new("popup")).order(egui::Order::Foreground).fixed_pos(track.min - Vec2::new(40.0, 0.0)).show(ctx, |ui| {
                    ui.allocate_exact_size(Vec2::new(120.0, 300.0), egui::Sense::click());
                });
            });
            got
        };
        run(&mut bar, vec![]);
        run(&mut bar, vec![egui::Event::PointerMoved(at)]);
        run(&mut bar, vec![]);
        let down = run(&mut bar, vec![ev(true)]);
        run(&mut bar, vec![ev(false)]);
        assert_eq!(down, None, "the popup has the press");
    }

    /// #296 review (the pointer slid off a held arrow before its first repeat: one step only): a held arrow
    /// or track repeats only while the pointer is on it.
    #[test]
    fn a_held_plane_scroll_bar_arrow_pauses_when_the_pointer_leaves_it() {
        let mut bar = Bar::new(false, 2500);
        bar.dt = 0.016;
        assert_eq!(press(&mut bar, 295.0), Some(2600));
        bar.pos = 2600;
        // Off the bar, to the side, then back on the arrow.
        bar.frame(vec![egui::Event::PointerMoved(Pos2::new(300.0, 395.0))]);
        assert!(hold(&mut bar, 1.0).is_empty(), "off the arrow: no repeat");
        bar.frame(vec![egui::Event::PointerMoved(bar.at(295.0))]);
        assert!(!hold(&mut bar, 0.3).is_empty(), "back on it: it goes on");
    }

    /// #296 follow-up (a drag to the end leaves the position at 7038 = M + 1 of 10000 - 2963):
    /// a drag past the end reaches M + 1.
    #[test]
    fn dragging_a_plane_scroll_bars_thumb_to_the_end_reaches_m_plus_one() {
        let mut bar = Bar::new(false, 2500);
        let thumb_at = bar.at(150.0);
        let ev = |pressed| event::primary(thumb_at, pressed);
        bar.frame(vec![egui::Event::PointerMoved(thumb_at)]);
        bar.frame(vec![]);
        bar.frame(vec![ev(true)]);
        let mut last = None;
        for along in [200.0, 260.0, 299.0] {
            if let Some(p) = bar.frame(vec![egui::Event::PointerMoved(bar.at(along))]).0 {
                last = Some(p);
                bar.pos = p;
            }
        }
        assert_eq!(last, Some(5001));
    }

    // ---- vector mode (#263, design U3) ----

    fn painted(vector: bool, size: Vec2, paint: impl Fn(&egui::Painter)) -> (Vec<egui::epaint::ClippedShape>, crate::raster::Canvas) {
        let rect = Rect::from_min_size(Pos2::ZERO, size);
        let ctx = egui::Context::default();
        let raw = egui::RawInput { screen_rect: Some(rect), ..Default::default() };
        let run = |ctx: &egui::Context| {
            let p = egui::Painter::new(ctx.clone(), egui::LayerId::background(), rect);
            if vector {
                crate::scene::with_vector(|| paint(&p));
            } else {
                paint(&p);
            }
        };
        let shapes = ctx.run(raw, run).shapes;
        let canvas = crate::raster::crisp(|| crate::raster::render(size, 1.0, None, run));
        (shapes, canvas)
    }

    /// #383: off Windows at egui's fractional scale (1.25 / 1.5 device pixels a point) the plane's regions (fill and
    /// frame) and the vector diagram's pixel lists (dotted lines, circles) are worked in device pixels: every rectangle's
    /// corner lies on a device pixel's corner, the frame pen is `round(ppp)` device pixels, and the lists' pixels lie
    /// on the line / circle given in points. At one pixel a point nothing changes.
    #[test]
    fn the_span_painters_work_in_device_pixels_at_a_fractional_scale() {
        let size = Vec2::new(120.0, 90.0);
        let clip = Rect::from_min_size(Pos2::new(4.0, 4.0), Vec2::new(100.0, 80.0));
        let rings = region_rings();
        let verts = |shapes: &[egui::epaint::ClippedShape]| -> Vec<Pos2> {
            shapes.iter().flat_map(|s| match &s.shape {
                egui::Shape::Mesh(m) => m.vertices.iter().map(|v| v.pos).collect::<Vec<_>>(),
                _ => Vec::new(),
            }).collect()
        };
        let one = verts(&painted(false, size, |p| paint_region(p, &rings, Some(Color32::from_rgba_unmultiplied(1, 2, 3, 128)), Color32::BLACK, clip)).0);
        let one_dev = crate::dpi::with_device(1.0, || verts(&painted(false, size, |p| paint_region(p, &rings, Some(Color32::from_rgba_unmultiplied(1, 2, 3, 128)), Color32::BLACK, clip)).0));
        assert_eq!(one, one_dev, "one pixel a point: unchanged");
        for ppp in [1.25f32, 1.5] {
            crate::dpi::with_device(ppp, || {
                let on_grid = |v: f32| (v * ppp - (v * ppp).round()).abs() < 1e-3;
                let (shapes, _) = painted(false, size, |p| paint_region(p, &rings, Some(Color32::from_rgba_unmultiplied(1, 2, 3, 128)), Color32::BLACK, clip));
                let v = verts(&shapes);
                assert!(!v.is_empty() && v.iter().all(|q| on_grid(q.x) && on_grid(q.y)), "ppp {ppp}: a region's corner off the device grid");
                // The frame's top row: as many device pixels tall as the pen.
                assert_eq!(span_pen(), ppp.round(), "ppp {ppp}");
                let (shapes, _) = painted(false, size, |p| {
                    gdi_dots(p, &span_line(Pos2::new(10.0, 10.0), Pos2::new(90.0, 60.0)), Color32::BLACK);
                    gdi_pixels(p, &span_circle(Pos2::new(60.0, 45.0), 30.0), Color32::BLACK, false);
                });
                let v = verts(&shapes);
                assert!(!v.is_empty() && v.iter().all(|q| on_grid(q.x) && on_grid(q.y)), "ppp {ppp}: a dot off the device grid");
                // The circle's and the line's pixels are those of the figures laid out in device pixels.
                let dev = |v: f32| (v * ppp) as i32;
                assert_eq!(span_circle(Pos2::new(60.0, 45.0), 30.0), circle_pixels((dev(60.0), dev(45.0)), dev(30.0)), "ppp {ppp}");
                assert_eq!(span_line(Pos2::new(10.0, 10.0), Pos2::new(90.0, 60.0)), line_pixels((dev(10.0), dev(10.0)), (dev(90.0), dev(60.0))), "ppp {ppp}");
            });
        }
    }

    /// An L-shaped region with a hole, at whole pixels as the painter gets them.
    fn region_rings() -> Vec<Vec<[f32; 2]>> {
        vec![
            vec![[10.0, 8.0], [93.0, 8.0], [93.0, 37.0], [51.0, 37.0], [51.0, 71.0], [10.0, 71.0]],
            vec![[22.0, 21.0], [40.0, 19.0], [38.0, 52.0], [20.0, 49.0]],
        ]
    }

    /// Vector mode: a region's translucent even-odd fill is one polygon (a callback carrying `Poly`, not a mesh of
    /// scanline runs) and its edge closed 1 px lines; the raster target fills the polygon with the scanline code, so the
    /// fill's pixels are those of the screen's runs exactly.
    #[test]
    fn a_vector_region_is_a_polygon_and_fills_the_same_pixels() {
        let size = Vec2::new(120.0, 90.0);
        let fill = crate::theme::alpha(200, 60, 40, dg::FILL_ALPHA);
        let rings = region_rings();
        let clip = Rect::from_min_size(Pos2::ZERO, size);
        let (shapes, vector) = painted(true, size, |p| paint_region(p, &rings, Some(fill), Color32::TRANSPARENT, clip));
        let polys: Vec<_> = shapes
            .iter()
            .filter_map(|c| match &c.shape {
                egui::Shape::Callback(cb) => cb.callback.downcast_ref::<crate::scene::Poly>().map(|p| (cb.rect, p)),
                _ => None,
            })
            .collect();
        assert_eq!(polys.len(), 1);
        let (bounds, poly) = polys[0];
        assert!(poly.even_odd && poly.fill == fill && poly.rings.len() == 2);
        assert!(bounds.contains(Pos2::new(10.0, 8.0)) && bounds.contains(Pos2::new(93.0, 71.0)));
        assert!(shapes.iter().all(|c| !matches!(c.shape, egui::Shape::Mesh(_))), "no scanline-run meshes");
        let (_, screen) = painted(false, size, |p| paint_region(p, &rings, Some(fill), Color32::TRANSPARENT, clip));
        assert!(screen.px.iter().filter(|&&p| p != [255, 255, 255]).count() > 2000, "the region is filled");
        assert!(vector.px == screen.px, "the polygon fills the pixels the runs fill");
        // The frame: one closed 1 px line per ring, in the frame colour.
        let frame = Color32::from_rgb(20, 90, 160);
        let (shapes, _) = painted(true, size, |p| paint_region(p, &rings, None, frame, clip));
        let lines: Vec<_> = shapes.iter().filter_map(|c| match &c.shape { egui::Shape::Path(p) => Some(p), _ => None }).collect();
        assert_eq!(lines.len(), 2);
        assert!(lines.iter().all(|l| l.closed && l.stroke.width == 1.0 && l.stroke.color == eframe::epaint::ColorMode::Solid(frame)));
        assert_eq!(lines[0].points.len(), 6);
    }

    /// A region the frame only (the reset region) draws no fill polygon, and the mode off keeps today's meshes.
    #[test]
    fn the_screen_region_is_unchanged_with_the_mode_off() {
        let size = Vec2::new(120.0, 90.0);
        let rings = region_rings();
        let clip = Rect::from_min_size(Pos2::ZERO, size);
        let (shapes, _) = painted(false, size, |p| paint_region(p, &rings, Some(Color32::from_rgba_unmultiplied(1, 2, 3, 128)), Color32::BLACK, clip));
        assert!(shapes.len() == 2 && shapes.iter().all(|c| matches!(c.shape, egui::Shape::Mesh(_))), "the fill's runs and the frame's runs");
        let spans = dg::scanline_spans(&rings, 0, 90);
        let (_, canvas) = painted(false, size, |p| paint_region(p, &rings, None, Color32::BLACK, clip));
        let mut want = crate::raster::Canvas::white(120, 90);
        for (y, a, b) in dg::frame_runs(&spans) {
            for x in a..b {
                want.px[y as usize * 120 + x as usize] = [0, 0, 0];
            }
        }
        assert!(canvas.px == want.px, "the frame is FrameRgn's pixels");
        // Vector mode with no fill: the frame lines alone.
        let (v, _) = painted(true, size, |p| paint_region(p, &rings, None, Color32::BLACK, clip));
        assert!(v.iter().all(|c| matches!(c.shape, egui::Shape::Path(_))));
    }

    /// The s = 1 look's dotted pens and ring in vector mode: a dashed stroke 3 on / 3 off (device px) and a circle,
    /// not pixels; on screen they stay the pixel meshes.
    #[test]
    fn vector_dots_and_rings_are_strokes() {
        let size = Vec2::new(200.0, 200.0);
        let ink = Color32::from_rgb(100, 100, 100);
        let (line, _) = painted(true, size, |p| dots_line(p, (100, 100), (100, 160), ink));
        assert!(line.iter().all(|c| matches!(c.shape, egui::Shape::LineSegment { .. } | egui::Shape::Path(_))), "{line:?}");
        let on: f32 = line
            .iter()
            .map(|c| match &c.shape {
                egui::Shape::LineSegment { points, .. } => (points[1] - points[0]).length(),
                egui::Shape::Path(p) => p.points.windows(2).map(|w| (w[1] - w[0]).length()).sum(),
                _ => 0.0,
            })
            .sum();
        assert!((on - 30.0).abs() < 3.1, "half of 60 px is ink: {on}");
        assert!(line.len() <= 12, "one segment per dash, not one rect per pixel: {}", line.len());
        let (ring, _) = painted(true, size, |p| circle_line(p, (100, 100), 60, AXES, false));
        // Outside its radius: the 1 px ring from 59 to 60 (the Ellipse box's).
        assert!(matches!(&ring[..], [c] if matches!(&c.shape, egui::Shape::Circle(k) if k.radius == 59.0 && k.center == Pos2::new(100.0, 100.0))), "{ring:?}");
        let (dots, _) = painted(true, size, |p| circle_line(p, (100, 100), 60, FRAME, true));
        assert!(dots.len() > 10 && dots.len() < 200 && dots.iter().all(|c| !matches!(c.shape, egui::Shape::Mesh(_))), "{} dashes", dots.len());
        // Screen: the pixel meshes.
        let (px, _) = painted(false, size, |p| gdi_dots(p, &line_pixels((100, 100), (100, 160)), ink));
        assert!(matches!(&px[..], [c] if matches!(c.shape, egui::Shape::Mesh(_))));
    }

    /// The dotted spokes of the s = 1 look on a diagonal: GDI counts three pixels on, three off along the major axis; the
    /// vector dash has the same length and phase, so the raster of the dashes lights the pixels of `gdi_dots` (within a
    /// pixel across, all but 5 % of the ink: a hairline's edge) and both dot counts agree.
    #[test]
    fn vector_dots_on_a_diagonal_have_gdis_length_and_phase() {
        let size = Vec2::new(120.0, 80.0);
        let ink = Color32::BLACK;
        for (a, b) in [(10, 10), (100, 55)].into_iter().zip([(100, 55), (10, 10)]).chain([((12, 60), (95, 20)), ((10, 10), (110, 14))]) {
            let (_, want) = painted(false, size, |p| gdi_dots(p, &line_pixels(a, b), ink));
            let (_, got) = painted(true, size, |p| dots_line(p, a, b, ink));
            let dark = |c: &crate::raster::Canvas, x: usize, y: usize| c.px[y * c.w + x][0] < 200;
            let near = |c: &crate::raster::Canvas, x: usize, y: usize| (y.saturating_sub(1)..=(y + 1).min(c.h - 1)).any(|yy| (x.saturating_sub(1)..=(x + 1).min(c.w - 1)).any(|xx| dark(c, xx, yy)));
            let (mut n, mut lost, mut m, mut lost_m) = (0, 0, 0, 0);
            for y in 0..want.h {
                for x in 0..want.w {
                    if dark(&want, x, y) {
                        n += 1;
                        lost += usize::from(!near(&got, x, y));
                    }
                    if dark(&got, x, y) {
                        m += 1;
                        lost_m += usize::from(!near(&want, x, y));
                    }
                }
            }
            eprintln!("{a:?} -> {b:?}: gdi {n} px, vector {m}; unmatched {lost} / {lost_m}");
            assert!(n > 20 && lost * 20 <= n && lost_m * 20 <= m, "{a:?} -> {b:?}: {lost} of {n}, {lost_m} of {m}");
        }
    }

    /// Every diagram page as printed (the integer print scale `s`): its pixels' hash per (system dpi, sheet dpi,
    /// preview, page). Made on the milestone tip before the display scaling (#155): the screen arm's `ds` never reaches
    /// a page (golden tables below; `FV_GOLDEN=1` prints them, see [`the_golden_page_parts_cover_every_row_once`]). The
    /// panes are as wide as the system dpi makes them on screen. Since #370 a page does not depend on the system dpi:
    /// every page at 120 / 158 / 192 dpi is its 96 dpi twin ([`assert_twins`]).
    ///
    /// `rich`: three channels are flagged on every diagram, a Rx and a differential pair are drawn, the readout tables
    /// are on, so the loci, legends, tables, phasors, bars and swatches are all printed; the sheets give the print
    /// scale s = 1, 2, 3, 4, 6 (96 / 192 / 300 / 400 / 600 dpi) and, at a 158 dpi system, s = 3 and 4 (300, 400).
    ///
    /// `part`: only the pages [`part_of`] gives that part (their rows in the table's order); `None`: every page.
    fn page_hashes(rich: bool, part: Option<Part>) -> Vec<Row> {
        use crate::printout::{Device, PageKind, PageSetup};
        let fonts = crate::app_fonts();
        let mut out = Vec::new();
        for dpi in if rich { vec![96u32, 158] } else { vec![96u32, 120, 158, 192] } {
            crate::dpi::set(dpi);
            let mut app = demo_app();
            app.docs[0].print_ticks = [true; 5];
            if rich {
                let names: Vec<String> = app.docs[0].osc.analog.iter().map(|c| c.id.clone()).collect();
                for c in &mut app.docs[0].chans[..3] {
                    c.on_freq = true;
                    c.on_circle = true;
                    c.on_vector = true;
                }
                app.docs[0].rx_pairs.push(ChanPair::new(names[0].clone(), names[1].clone()));
                app.docs[0].dif_pairs.push(ChanPair::new(names[0].clone(), names[2].clone()));
                app.insts[PaneId::VECTOR].opts.vec_show_values = true;
                app.insts[PaneId::CIRCLE].opts.circle_readout = 1;
                app.insts[PaneId::DIFFERENTIAL].opts.diff_values = true;
            }
            app.geo.view_width = 1700.0;
            app.geo.view_rects = None;
            let k = crate::dpi::k();
            app.geo.pane_canvas.push((PaneId::CIRCLE, Rect::from_min_size(Pos2::ZERO, Vec2::new(437.0, 301.0) * k)));
            app.geo.pane_canvas.push((PaneId::FREQUENCY, Rect::from_min_size(Pos2::ZERO, Vec2::new(640.0, 360.0) * k)));
            let setup = PageSetup::default();
            let sheets: &[(u32, bool)] = if rich {
                if dpi == 96 { &[(96, false), (192, false), (300, false), (400, false), (600, false)] } else { &[(300, false), (400, false)] }
            } else if dpi <= 120 { &[(110, true), (150, false), (300, false)] } else { &[(110, true), (150, false)] };
            for &(sheet, preview) in sheets {
                let job = app.print_job(0, Device::sheet(&setup, sheet as f32), setup);
                for i in 0..job.pages.len() {
                    if !matches!(job.pages[i], PageKind::Diagram(_)) || part.is_some_and(|p| part_of(rich, dpi, sheet, i) != p) {
                        continue;
                    }
                    let c = app.render_page(&fonts, &job, i, preview);
                    let mut h = 0xcbf2_9ce4_8422_2325u64;
                    for v in std::iter::once([c.w as u8, (c.w >> 8) as u8, c.h as u8]).chain(c.px.iter().copied()) {
                        for b in v {
                            h = (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3);
                        }
                    }
                    out.push((dpi, sheet, preview, i, h));
                }
            }
        }
        crate::dpi::set(96);
        out
    }

    /// A golden row: (system dpi, sheet dpi, preview, page, hash).
    type Row = (u32, u32, bool, usize, u64);

    /// The golden pages are printed in parts that run side by side (#514): one test a part, comparing the part's pages
    /// with the rows of `GOLDEN_PAGES` (`rich` false) or `GOLDEN_RICH` (true) that [`part_of`] gives the same part.
    /// Each line makes the part and its test, so no part is without one.
    macro_rules! golden_parts {
        ($($part:ident($rich:literal) => $test:ident,)*) => {
            #[derive(Clone, Copy, PartialEq, Debug)]
            enum Part {
                $($part,)*
            }

            const PARTS: &[(Part, bool)] = &[$((Part::$part, $rich),)*];

            $(
                #[test]
                fn $test() {
                    check_part($rich, Part::$part);
                }
            )*
        };
    }

    golden_parts! {
        Plain96And158(false) => the_printed_diagram_pages_are_unchanged_at_96_and_158_dpi,
        Plain120And192(false) => the_printed_diagram_pages_are_unchanged_at_120_and_192_dpi,
        RichTo300(true) => the_printed_diagram_pages_with_content_are_unchanged_on_sheets_to_300_dpi,
        Rich300At158(true) => the_printed_diagram_pages_with_content_are_unchanged_at_158_dpi_on_300_dpi,
        Rich400(true) => the_printed_diagram_pages_with_content_are_unchanged_on_400_dpi,
        Rich400At158(true) => the_printed_diagram_pages_with_content_are_unchanged_at_158_dpi_on_400_dpi,
        Rich600First(true) => the_printed_diagram_pages_with_content_are_unchanged_on_600_dpi_pages_1_and_2,
        Rich600Rest(true) => the_printed_diagram_pages_with_content_are_unchanged_on_600_dpi_other_pages,
    }

    /// The part that prints a page and holds its row. Every page and every row has one, a sheet or a page the tables
    /// do not know too, so none is passed over. Split by what a page costs, which goes with its sheet's pixels. Each
    /// plain part keeps two system resolutions, and `RichTo300` three sheets: what one page leaves behind for the next
    /// (a scale not put back) shows only where both are printed by one test.
    fn part_of(rich: bool, dpi: u32, sheet: u32, page: usize) -> Part {
        match (rich, dpi, sheet) {
            (false, 96 | 158, _) => Part::Plain96And158,
            (false, ..) => Part::Plain120And192,
            (true, _, 600) if page <= 2 => Part::Rich600First,
            (true, _, 600) => Part::Rich600Rest,
            (true, 96, 400) => Part::Rich400,
            (true, _, 400) => Part::Rich400At158,
            (true, 96, _) => Part::RichTo300,
            (true, ..) => Part::Rich300At158,
        }
    }

    fn golden_table(rich: bool) -> &'static [Row] {
        if rich { GOLDEN_RICH } else { GOLDEN_PAGES }
    }

    /// The rows of a table that are `part`'s, in the table's order.
    fn part_rows(rich: bool, part: Part) -> Vec<Row> {
        golden_table(rich).iter().copied().filter(|r| part_of(rich, r.0, r.1, r.3) == part).collect()
    }

    /// A part's pages are its rows of the table.
    ///
    /// The history of `GOLDEN_PAGES`: the vector pages, the second, changed in 0.9.0 (with no channel the values
    /// table's lone top rule is gone). The circle and differential pages at 300 dpi changed in diff-pan by one grey
    /// level on a few dozen text pixels: the edge labels and the scale's value are laid out to be measured before they
    /// are painted; their texts and places are unchanged. In 0.10.0, #370, the pages at 120 / 158 / 192 dpi were
    /// re-made: each is now its 96 dpi twin.
    ///
    /// The pages with every diagram filled (`GOLDEN_RICH`, see `page_hashes`) were made on the milestone tip d1703e4
    /// (the circle and differential pages at 192 to 600 dpi re-made in diff-pan: one grey level on a few dozen text
    /// pixels, as above; in 0.10.0, #370, the 158 dpi rows moved to 300 and 400 dpi sheets, with 96 dpi twins).
    fn check_part(rich: bool, part: Part) {
        assert_eq!(page_hashes(rich, Some(part)), part_rows(rich, part));
    }

    /// Every row of both tables is in exactly one part ([`part_of`] gives one; here: a part of the same table), and no
    /// part is empty. The system dpi twins (#370) are checked on the tables: the parts hold every printed page to its
    /// row, so equal rows are equal pages.
    ///
    /// `FV_GOLDEN=1 cargo test -p fastview-gui the_golden_page_parts -- --nocapture` prints every page's row, table by
    /// table in the tables' order, to paste into them.
    #[test]
    fn the_golden_page_parts_cover_every_row_once() {
        if std::env::var_os("FV_GOLDEN").is_some() {
            for (name, rich) in [("GOLDEN_RICH", true), ("GOLDEN_PAGES", false)] {
                eprintln!("{name}:");
                for g in page_hashes(rich, None) {
                    eprintln!("    {g:?},");
                }
            }
        }
        for rich in [false, true] {
            let mut held = 0;
            for &(part, _) in PARTS.iter().filter(|p| p.1 == rich) {
                let rows = part_rows(rich, part).len();
                assert!(rows > 0, "{part:?} holds no row");
                held += rows;
            }
            assert_eq!(held, golden_table(rich).len(), "a row (rich {rich}) is in no part of its table");
            assert_twins(golden_table(rich));
        }
    }

    /// #370: every page printed at another system dpi is the same as at 96 dpi (same sheet, preview and page).
    fn assert_twins(got: &[Row]) {
        let mut twins = 0;
        for &(dpi, sheet, preview, i, h) in got.iter().filter(|g| g.0 != 96) {
            let base = got.iter().find(|g| (g.0, g.1, g.2, g.3) == (96, sheet, preview, i)).expect("a 96 dpi twin");
            assert_eq!(h, base.4, "page {i} on a {sheet} dpi sheet (preview {preview}) at {dpi} dpi differs from 96 dpi");
            twins += 1;
        }
        assert!(twins > 0);
    }

    const GOLDEN_RICH: &[(u32, u32, bool, usize, u64)] = &[
    (96, 96, false, 1, 4468952163419122464),
    (96, 96, false, 2, 3422094879517752064),
    (96, 96, false, 3, 414518558691629137),
    (96, 96, false, 4, 4949979727902058378),
    (96, 192, false, 1, 8832186698478733362),
    (96, 192, false, 2, 14703064189859268549),
    (96, 192, false, 3, 11178490647370052034),
    (96, 192, false, 4, 1977017589514496226),
    (96, 300, false, 1, 9952439852995747245),
    (96, 300, false, 2, 3259681560426736126),
    (96, 300, false, 3, 16405474996926587483),
    (96, 300, false, 4, 9270370342290499635),
    (96, 400, false, 1, 14915696534482854219),
    (96, 400, false, 2, 4294652543260630893),
    (96, 400, false, 3, 4131672681872197395),
    (96, 400, false, 4, 5657440919747850154),
    (96, 600, false, 1, 4183400853925918808),
    (96, 600, false, 2, 14996351523674776401),
    (96, 600, false, 3, 15181586421665311498),
    (96, 600, false, 4, 16334221566575265544),
    (158, 300, false, 1, 9952439852995747245),
    (158, 300, false, 2, 3259681560426736126),
    (158, 300, false, 3, 16405474996926587483),
    (158, 300, false, 4, 9270370342290499635),
    (158, 400, false, 1, 14915696534482854219),
    (158, 400, false, 2, 4294652543260630893),
    (158, 400, false, 3, 4131672681872197395),
    (158, 400, false, 4, 5657440919747850154),
    ];

    const GOLDEN_PAGES: &[(u32, u32, bool, usize, u64)] = &[
    (96, 110, true, 1, 6249004196838408498),
    (96, 110, true, 2, 11535502309521546083),
    (96, 110, true, 3, 8651213763621141187),
    (96, 110, true, 4, 17211578997050649264),
    (96, 150, false, 1, 2090805391101425069),
    (96, 150, false, 2, 17357797001796820817),
    (96, 150, false, 3, 15176202087960519957),
    (96, 150, false, 4, 1181439644249389048),
    (96, 300, false, 1, 6027757247220426794),
    (96, 300, false, 2, 13603460489670233203),
    (96, 300, false, 3, 9977956597857596794),
    (96, 300, false, 4, 13120135967502545371),
    (120, 110, true, 1, 6249004196838408498),
    (120, 110, true, 2, 11535502309521546083),
    (120, 110, true, 3, 8651213763621141187),
    (120, 110, true, 4, 17211578997050649264),
    (120, 150, false, 1, 2090805391101425069),
    (120, 150, false, 2, 17357797001796820817),
    (120, 150, false, 3, 15176202087960519957),
    (120, 150, false, 4, 1181439644249389048),
    (120, 300, false, 1, 6027757247220426794),
    (120, 300, false, 2, 13603460489670233203),
    (120, 300, false, 3, 9977956597857596794),
    (120, 300, false, 4, 13120135967502545371),
    (158, 110, true, 1, 6249004196838408498),
    (158, 110, true, 2, 11535502309521546083),
    (158, 110, true, 3, 8651213763621141187),
    (158, 110, true, 4, 17211578997050649264),
    (158, 150, false, 1, 2090805391101425069),
    (158, 150, false, 2, 17357797001796820817),
    (158, 150, false, 3, 15176202087960519957),
    (158, 150, false, 4, 1181439644249389048),
    (192, 110, true, 1, 6249004196838408498),
    (192, 110, true, 2, 11535502309521546083),
    (192, 110, true, 3, 8651213763621141187),
    (192, 110, true, 4, 17211578997050649264),
    (192, 150, false, 1, 2090805391101425069),
    (192, 150, false, 2, 17357797001796820817),
    (192, 150, false, 3, 15176202087960519957),
    (192, 150, false, 4, 1181439644249389048),
    ];

    /// A region whose rings are all degenerate has no fill to send: no empty polygon on the page.
    #[test]
    fn a_vector_region_without_a_usable_ring_has_no_polygon() {
        let size = Vec2::new(60.0, 60.0);
        let clip = Rect::from_min_size(Pos2::ZERO, size);
        let rings = vec![vec![[5.0, 5.0], [20.0, 20.0]], vec![[7.0, 7.0]]];
        let (shapes, _) = painted(true, size, |p| paint_region(p, &rings, Some(Color32::from_rgba_unmultiplied(9, 9, 9, 99)), Color32::BLACK, clip));
        assert!(shapes.iter().all(|c| !matches!(c.shape, egui::Shape::Callback(_))));
    }
}

#[cfg(test)]
#[path = "diagram_scale_tests.rs"]
mod scale_tests;
