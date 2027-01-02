//! Tests of the ruler and the difference band; the printout's tests read a band through them too.

use super::*;
use crate::testkit::demo_app;

/// A run of rows: its top and its bottom edge.
type Rows = (f32, f32);

/// What a band shows: edges in device pixels from the band's top, down.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct BandInk {
    /// The bottom edge of the line between the channels and the band.
    pub line: f32,
    /// The numbers' ink, the dimension lines, their end ticks and heads.
    pub num: Rows,
    pub arrow: Rows,
    pub ticks: Rows,
    pub heads: Rows,
    /// Where the dimension lines lie: the row the heads' tips are on.
    pub tip: f32,
    /// The top of the marks' labels' ink.
    pub labels: f32,
    /// Where the vertical visors end.
    pub visors: f32,
}

impl BandInk {
    /// Free rows between the line and the numbers, the numbers and the arrow, the arrow and the marks' labels.
    pub fn gaps(&self) -> [f32; 3] {
        [self.num.0 - self.line, self.arrow.0 - self.num.1, self.labels - self.arrow.1.max(self.ticks.1).max(self.heads.1)]
    }

    /// What is wrong with the band, if anything. `grid`: the layout's pixel in device pixels (one on the screen; a page
    /// is laid out in whole points).
    pub fn check(&self, what: &str, grid: f32) -> Result<(), String> {
        // The rounding of a fractional scale.
        const EPS: f32 = 0.001;
        let top = self.num.0.min(self.ticks.0).min(self.heads.0).min(self.arrow.0);
        let steps = self.tip / grid;
        let faults = [
            (self.gaps().iter().any(|&g| g < 1.0 - EPS), "under one free row above the number, under it or under the arrow"),
            (top <= self.line, "something starts on the band's top line or above it"),
            // (Half a pixel: the heads' edges are not rounded at a fractional number of pixels per point.)
            (self.heads.0 < self.num.1 - 0.5 - EPS, "the heads reach into the number"),
            (self.ticks.1 > self.visors + EPS, "a tick ends below its visor"),
            ((steps - steps.round()).abs() > EPS, "the arrow is not a whole number of pixels from the band's top"),
        ];
        match faults.iter().find(|f| f.0) {
            None => Ok(()),
            Some((_, fault)) => Err(format!("{what}: {fault}; free rows {:?}; {self:?}", self.gaps())),
        }
    }
}

fn join(a: Rows, b: Rows) -> Rows {
    (a.0.min(b.0), a.1.max(b.1))
}

/// The demo record with the difference band and three visors far enough apart for a number at every unit.
pub(crate) fn app_with_visors() -> App {
    let mut app = demo_app();
    let d = app.active_doc_mut().unwrap();
    (d.diff_band, d.show_grid, d.v_shown) = (true, false, [true; 3]);
    (d.main_cursor, d.aux_cursor, d.v3_cursor) = (3, 11, 20);
    (d.first, d.xscale) = (0, Some(1.0));
    app
}

/// Read the band at `band` (its rectangle, right of the panel, in points) out of a frame's or a page's shapes. A text
/// lies on whole device pixels (the tessellator's rounding) and its mesh is its glyphs' own pixels.
pub(crate) fn read_band(shapes: &[egui::epaint::ClippedShape], ppp: f32, band: Rect) -> BandInk {
    const NONE: Rows = (f32::MAX, f32::MIN);
    let rel = |a: f32, b: f32| ((a - band.top()) * ppp, (b - band.top()) * ppp);
    let black = eframe::epaint::ColorMode::Solid(crate::theme::TEXT);
    let mut texts: Vec<Rows> = Vec::new();
    let (mut line, mut arrow, mut ticks, mut heads, mut visors) = (NONE, NONE, NONE, NONE, NONE);
    for s in shapes {
        match &s.shape {
            Shape::Text(t) => {
                let (cell, y) = (t.galley.rect.translate(t.pos.to_vec2()), (t.pos.y * ppp).round() / ppp);
                if cell.left() > band.left() && cell.bottom() > band.top() && cell.bottom() < band.bottom() {
                    texts.push(rel(y + t.galley.mesh_bounds.top(), y + t.galley.mesh_bounds.bottom()));
                }
            }
            // Black lines in the band's rows: the arrows', and the band's own top line (snapped to a pixel, up to one above).
            Shape::LineSegment { points: [a, b], stroke } if stroke.color == black && a.y.max(b.y) > band.top() - 1.0 && a.y.max(b.y) < band.bottom() - 1.0 => {
                let half = stroke.width / 2.0;
                if a.x == b.x {
                    ticks = join(ticks, rel(a.y.min(b.y), a.y.max(b.y)));
                } else if a.x < band.left() {
                    line = join(line, rel(a.y - half, a.y + half));
                } else {
                    arrow = join(arrow, rel(a.y - half, a.y + half));
                }
            }
            Shape::LineSegment { points: [a, b], stroke } if a.x == b.x && a.x > band.left() && crate::theme::VISOR.iter().any(|&c| stroke.color == eframe::epaint::ColorMode::Solid(c)) => {
                visors = join(visors, rel(a.y.min(b.y), a.y.max(b.y)));
            }
            Shape::Path(p) if p.fill == crate::theme::TEXT && p.points.iter().all(|q| band.expand2(Vec2::new(0.0, 5.0)).contains(*q)) => {
                heads = p.points.iter().fold(heads, |h, q| join(h, rel(q.y, q.y)));
            }
            _ => {}
        }
    }
    // In the order of painting: the three marks' labels, then the two numbers.
    assert_eq!(texts.len(), 5, "three marks' labels and two numbers in {band:?}");
    assert!(line != NONE && arrow != NONE && ticks != NONE && heads != NONE && visors != NONE, "{line:?} {arrow:?} {ticks:?} {heads:?} {visors:?}");
    let all = |t: &[Rows]| t.iter().copied().fold(NONE, join);
    BandInk { line: line.1, num: all(&texts[3..]), arrow, ticks, heads, tip: (heads.0 + heads.1) / 2.0, labels: all(&texts[..3]).0, visors: visors.1 }
}

/// Display scales from 100 % to the most Windows allows, 500 %.
const DPIS: [u32; 11] = [96, 112, 120, 144, 158, 168, 192, 240, 288, 384, 480];
const UNITS: [TimeUnit; 5] = [TimeUnit::Micro, TimeUnit::Milli, TimeUnit::Sec, TimeUnit::Absolute, TimeUnit::Samples];
/// The band's place on the test's screen, at 100 %.
const TOP: f32 = 20.0;
const LEFT: f32 = 10.0;

/// A context with the program's fonts at `ppp` device pixels per point.
fn context(ppp: f32) -> egui::Context {
    let ctx = egui::Context::default();
    ctx.set_fonts(crate::app_fonts());
    ctx.set_pixels_per_point(ppp);
    let _ = ctx.run(egui::RawInput::default(), |_| {});
    ctx
}

/// Paint the band and the visors over it (`what`: which of the two), at this thread's scales, on `ctx`; its rectangle.
fn paint_band(ctx: &egui::Context, doc: &crate::app::Doc, print: bool, what: (bool, bool)) -> Rect {
    let right = LEFT + 24.0 * g::px_per_sample() as f32;
    let fr = LaneFrame::new(doc, Vec::new(), Vec::new(), LanePlace { first: 0, f: 1.0, x0: 0.0, left: LEFT, right, top: 0.0, ruler_bottom: TOP + g::diff_band_h() + g::ruler_h() });
    let (ov, painter) = (fr.osc_view(print, None), ctx.layer_painter(egui::LayerId::background()));
    if what.0 {
        ov.band(&painter, fr.ruler_top, right, false);
    }
    if what.1 {
        ov.vizirs(&painter, 0.0, fr.v_bottom, false);
    }
    Rect::from_min_max(Pos2::new(LEFT, TOP), Pos2::new(right, fr.ruler_top))
}

fn measure(ctx: &egui::Context, doc: &crate::app::Doc, print: bool) -> BandInk {
    let mut band = Rect::NOTHING;
    let out = ctx.run(egui::RawInput { max_texture_side: Some(16384), ..Default::default() }, |ctx| band = paint_band(ctx, doc, print, (true, true)));
    read_band(&out.shapes, ctx.pixels_per_point(), band)
}

/// The display scales of [`DPIS`] x every channel-area scale the ribbon offers x 1, 1.25, 1.5 and 2 device pixels per
/// point (other fractions are not swept) x every time unit; at one pixel per point (Windows) also every display scale
/// between, in ms; on paper
/// (always at 96 dpi and one device pixel per point in the layout) the resolutions a page is drawn at: from one
/// pixel a point (a preview is drawn no coarser, then shrunk) to 600 dpi. `FV_BAND_TABLE=1` prints the geometry with
/// the unit ms.
#[test]
fn the_arrow_and_its_number_fit_in_the_band_at_every_scale() {
    let mut app = app_with_visors();
    let table = std::env::var_os("FV_BAND_TABLE").is_some();
    let (mut bad, mut runs) = (Vec::new(), 0);
    let screens = [1.0, 1.25, 1.5, 2.0].map(|ppp| (ppp, false));
    let paper = [1.0, 1.5625, 2.0833, 3.125, 6.25].map(|ppp| (ppp, true));
    for (ppp, print) in screens.into_iter().chain(paper) {
        let ctx = context(ppp);
        for &dpi in if print { &DPIS[..1] } else { &DPIS[..] } {
            for percent in App::AREA_SCALES {
                for unit in UNITS {
                    app.docs[0].time_unit = unit;
                    let ink = crate::dpi::with_dpi_zoom(dpi, f32::from(percent) / 100.0, || crate::dpi::with_device(if print { 1.0 } else { ppp }, || measure(&ctx, &app.docs[0], print)));
                    let what = format!("{} {ppp} px a point, {dpi} dpi, area {percent} %, {unit:?}", if print { "paper" } else { "screen" });
                    if table && unit == TimeUnit::Milli {
                        println!("{what}: gaps {:?} {ink:?}", ink.gaps());
                    }
                    runs += 1;
                    bad.extend(ink.check(&what, if print { ppp } else { 1.0 }).err());
                }
            }
        }
    }
    let ctx = context(1.0);
    app.docs[0].time_unit = TimeUnit::Milli;
    for dpi in DPIS[0]..=DPIS[DPIS.len() - 1] {
        for percent in App::AREA_SCALES {
            let ink = crate::dpi::with_dpi_zoom(dpi, f32::from(percent) / 100.0, || measure(&ctx, &app.docs[0], false));
            runs += 1;
            bad.extend(ink.check(&format!("screen, {dpi} dpi, area {percent} %"), 1.0).err());
        }
    }
    assert!(bad.is_empty(), "{} of {runs} combinations; the first: {:#?}", bad.len(), &bad[..bad.len().min(4)]);
}

/// On the pixels, smooth as the screen draws them: in a visor's columns, from its last rows down to the mark's label,
/// the band adds nothing, so no dark row of an end tick shows under the coloured line.
#[test]
fn no_tick_shows_under_the_end_of_a_visor() {
    let mut app = app_with_visors();
    app.docs[0].time_unit = TimeUnit::Milli;
    let mut bad = Vec::new();
    for (dpi, percent, ppp) in [(96, 75, 1.0), (96, 100, 1.0), (96, 150, 1.0), (112, 75, 1.0), (120, 100, 1.0), (120, 125, 1.0), (144, 100, 1.0), (144, 175, 1.0), (168, 150, 1.0), (192, 75, 1.0), (192, 100, 1.0), (192, 200, 1.0), (96, 75, 1.25), (96, 100, 1.25), (96, 100, 1.5), (96, 100, 2.0)] {
        crate::dpi::with_dpi_zoom(dpi, percent as f32 / 100.0, || {
            crate::dpi::with_device(ppp, || {
                let size = Vec2::new(LEFT + 24.0 * g::px_per_sample() as f32, TOP + g::diff_band_h());
                let picture = |band: bool| {
                    crate::raster::render(size, ppp, Some(&crate::app_fonts()), |ctx| {
                        paint_band(ctx, &app.docs[0], false, (band, true));
                    })
                };
                let (with, without) = (picture(true), picture(false));
                let ink = measure(&context(ppp), &app.docs[0], false);
                let row = |y: f32| (TOP * ppp + y).floor() as usize;
                for k in [3.0, 11.0, 20.0] {
                    let x = ((LEFT + (k * g::px_per_sample() as f32).trunc()) * ppp) as usize;
                    for y in row(ink.visors) - 1..row(ink.labels) - 1 {
                        let (a, b) = (with.get(x, y), without.get(x, y));
                        // (Two levels: the rounding of a pixel blended over another.)
                        if a.iter().zip(b).any(|(&a, b)| a.abs_diff(b) > 2) {
                            bad.push(format!("{dpi} dpi, area {percent} %, {ppp} px a point, sample {k}, {} rows from the visor's end: {a:?}, the visor alone {b:?}", y as i64 - row(ink.visors) as i64));
                        }
                    }
                }
            })
        });
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

/// The same on the pixels: down the middle of a number and down an end tick there is a white row between the line,
/// the number, the arrow and the marks' label.
#[test]
fn the_pixels_of_the_band_leave_white_rows_around_the_arrow_and_its_number() {
    let mut app = app_with_visors();
    app.docs[0].time_unit = TimeUnit::Milli;
    for (dpi, percent, ppp) in [(96, 75, 1.0), (96, 100, 1.0), (96, 200, 1.0), (120, 100, 1.0), (144, 100, 1.0), (192, 75, 1.0), (192, 200, 1.0), (96, 100, 1.25), (96, 75, 1.5), (96, 100, 1.5), (96, 100, 2.0)] {
        crate::dpi::with_dpi_zoom(dpi, percent as f32 / 100.0, || {
            crate::dpi::with_device(ppp, || {
                let size = Vec2::new(LEFT + 24.0 * g::px_per_sample() as f32, TOP + g::diff_band_h());
                let c = crate::raster::crisp(|| crate::raster::render(size, ppp, Some(&crate::app_fonts()), |ctx| {
                    paint_band(ctx, &app.docs[0], false, (true, false));
                }));
                // The runs of rows with ink among the columns `x0..x1` (points): each run's top and bottom edge, down
                // to a point above the ruler's top line.
                let rows = c.h - ppp.ceil() as usize;
                let runs = |x0: f32, x1: f32| -> Vec<(usize, usize)> {
                    let (a, b) = ((x0 * ppp) as usize, (x1 * ppp) as usize);
                    let mut out: Vec<(usize, usize)> = Vec::new();
                    for y in (0..rows).filter(|&y| (a..b).any(|x| c.get(x, y) != [255; 3])) {
                        match out.last_mut() {
                            Some(r) if r.1 == y => r.1 = y + 1,
                            _ => out.push((y, y + 1)),
                        }
                    }
                    out
                };
                let what = format!("{dpi} dpi, area {percent} %, {ppp} px a point");
                let x = |k: f32| LEFT + k * g::px_per_sample() as f32;
                // Visors at samples 3 and 11: the number's middle is at 7, the ticks at 3 (its label under it).
                let number = runs(x(7.0) - crate::dpi::zs(6.0), x(7.0) + crate::dpi::zs(6.0));
                assert_eq!(number.len(), 3, "{what}: the line, the number, the arrow: {number:?}");
                let tick = runs(x(3.0) - crate::dpi::zs(4.0), x(3.0) + crate::dpi::zs(4.0));
                assert_eq!(tick.len(), 3, "{what}: the line, the tick, the mark's label: {tick:?}");
                // The line is the first run (at two pixels a point it is centred on the band's edge: one row above it).
                let line = ((TOP * ppp).round() as usize - usize::from(ppp == 2.0), ((TOP + g::line_w()) * ppp).round() as usize - usize::from(ppp == 2.0));
                assert_eq!((number[0], tick[0]), (line, line), "{what}: the line alone, nothing on it or above it");
            })
        });
    }
}
