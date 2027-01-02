//! Printing: the print job and its pages (the oscillogram slices, the
//! header, the footer, the diagram pages) and page setup.
//!
//! A job is a queue of pages: the oscillogram cut into `N` slices (when
//! «Осцилограма» is ticked), then one page each for the ticked frequency,
//! vector, circle and differential diagrams. The oscillogram is
//! painted as on screen — the current horizontal window, all visible lanes
//! stacked from the top — fit to the printable width, with a time ruler at
//! the bottom of every page; each page gets the header above and the footer
//! below its margin rectangle. Pages are painted off screen with egui and
//! rasterised (`raster`).

use crate::app::{App, CopyFocus, Pane, PaneId};
use crate::i18n::{tr, tr_args};
use crate::lanes::{self, LaneFrame, LanePlace, OscView, Row};
use crate::oscgeom as g;
use crate::raster::{self, Canvas, RasterParts};
pub(crate) use crate::raster::Device;
use crate::scene::{self, Layer, Scene, Target};
use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Stroke, Vec2};

/// The sheet (paper selection is disabled in page setup: PSD_DISABLEPAPER).
pub const A4_MM: (f32, f32) = (210.0, 297.0);

/// «Print Parameters» (as `LoadCustomState` / `SaveCustomState` keep
/// them): margins in 0.01 mm (default 2000 = 20 mm) and the
/// orientation (1 portrait, 2 landscape).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PageSetup {
    /// Left, top, right, bottom.
    pub margins: [i32; 4],
    pub portrait: bool,
    /// «Print at 100 %» (#395): the channel pages are laid out at item 35 = 100 %, the automatic panel width and no
    /// lane height factors, as before they followed the screen. Off: they follow what the user chose on screen.
    pub at_100: bool,
}

impl Default for PageSetup {
    fn default() -> Self {
        PageSetup { margins: [2000; 4], portrait: true, at_100: false }
    }
}

/// The key of [`PageSetup::at_100`] in the settings (beside the margins and the orientation).
const AT_100_KEY: &str = "Print Parameters/Print At 100";

const KEYS: [&str; 4] = ["Left Margin", "Top Margin", "Right Margin", "Bottom Margin"];

impl PageSetup {
    pub fn load(v: &std::collections::HashMap<String, String>) -> PageSetup {
        let mut s = PageSetup::default();
        for (m, k) in s.margins.iter_mut().zip(KEYS) {
            if let Some(x) = v.get(&format!("Print Parameters/{k}")).and_then(|x| x.parse().ok()) {
                *m = x;
            }
        }
        if let Some(o) = v.get("Print Parameters/Page Orientation").and_then(|x| x.parse::<i32>().ok()) {
            s.portrait = o != 2;
        }
        s.at_100 = v.get(AT_100_KEY).is_some_and(|x| x.trim() == "1");
        s
    }

    pub fn store(&self, v: &mut std::collections::HashMap<String, String>) {
        for (m, k) in self.margins.iter().zip(KEYS) {
            v.insert(format!("Print Parameters/{k}"), m.to_string());
        }
        v.insert("Print Parameters/Page Orientation".into(), if self.portrait { "1" } else { "2" }.into());
        v.insert(AT_100_KEY.into(), if self.at_100 { "1" } else { "0" }.into());
    }

    /// The A4 sheet in mm, oriented.
    pub fn sheet_mm(&self) -> (f32, f32) {
        self.oriented(A4_MM)
    }

    /// Portrait hardware margins (l, t, r, b) as the oriented page sees
    /// them: landscape turns the sheet a quarter counter-clockwise, its
    /// left the portrait bottom (GDI's landscape PHYSICALOFFSET).
    pub fn oriented_margins(&self, [l, t, r, b]: [f32; 4]) -> [f32; 4] {
        if self.portrait {
            [l, t, r, b]
        } else {
            [b, l, t, r]
        }
    }

    /// A portrait paper size turned by the orientation.
    pub fn oriented(&self, (w, h): (f32, f32)) -> (f32, f32) {
        if self.portrait {
            (w, h)
        } else {
            (h, w)
        }
    }
}

/// The page setup as the print target ([`Device`], the rasteriser's) reads it: `Device::sheet` and `margin_rect`.
impl raster::PaperSetup for PageSetup {
    fn sheet_mm(&self) -> (f32, f32) {
        PageSetup::sheet_mm(self)
    }

    fn margins(&self) -> [i32; 4] {
        self.margins
    }
}

/// The diagram pages' scale: printer pixels per layout pixel of a page laid out at 100 % (96 dpi), to a whole number —
/// 6 at 600 dpi, 1 at 150 dpi. Like the channel pages, a diagram page does not depend on the screen's display scale, so
/// the same page prints the same at 100 % and 165 % (#370).
pub fn diagram_scale(dpi: f32) -> f32 {
    (dpi / 96.0).floor().max(1.0)
}

/// What one page shows.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PageKind {
    /// Oscillogram slice `i` (0-based).
    Osc(usize),
    Diagram(PaneId),
}

/// The pages of a job: the checkboxes are the oscillogram and the
/// frequency, vector, circle and differential diagrams. A ticked type prints its first diagram, then each of `copies`
/// of that type (the shown ones), each on its own page (#156).
pub fn page_queue(ticks: [bool; 5], osc_pages: usize, copies: &[PaneId]) -> Vec<PageKind> {
    let mut q: Vec<PageKind> = if ticks[0] { (0..osc_pages).map(PageKind::Osc).collect() } else { Vec::new() };
    for (t, p) in ticks[1..].iter().zip([PaneId::FREQUENCY, PaneId::VECTOR, PaneId::CIRCLE, PaneId::DIFFERENTIAL]) {
        if *t {
            q.push(PageKind::Diagram(p));
            q.extend(copies.iter().filter(|c| c.kind == p.kind && c.n != 0).map(|&c| PageKind::Diagram(c)));
        }
    }
    q
}

/// The oscillogram's page count: visible lanes packed into
/// pages of `p` client px, each keeping `band` (30, or 75 with the
/// difference band) for its ruler; a lane that reaches the band starts the
/// next page.
pub fn osc_page_count(heights: &[f32], band: f32, p: f32) -> usize {
    let (mut pages, mut acc) = (1usize, 0.0f32);
    for &h in heights {
        acc += h;
        if acc >= p - band {
            pages += 1;
            acc = h;
        }
    }
    pages
}

/// Lane positions on the stacked print image.
#[derive(Debug, Clone, PartialEq)]
pub struct Paged {
    /// Top of each lane's waveform and stats; a lane that would reach the
    /// band moves to the next page's top − 1 after a ruler is drawn there.
    pub tops: Vec<f32>,
    /// Where each lane's background is drawn: checked after drawing, so the
    /// background of the lane that moves stays behind on the old page.
    pub bg_tops: Vec<f32>,
    /// A ruler drawn (bottom at this y) just before lane `i`.
    pub ruler_before: Vec<Option<f32>>,
}

/// A printed lane never grows past what one page holds beside its ruler (`page_h - band - 1`): a lane dragged taller
/// than a page, or made so by a large item-35 scale, would otherwise move to the next page and still overrun it, with
/// the next lane drawn over its rest (#395). The curves scale to the lane height.
pub fn cap_lanes(rows: &mut [Row], band: f32, page_h: f32) {
    let cap = (page_h - band - 1.0).max(1.0);
    for r in rows {
        r.h = r.h.min(cap);
    }
}

pub fn paged_tops(heights: &[f32], band: f32, p: f32) -> Paged {
    let mut out = Paged { tops: Vec::new(), bg_tops: Vec::new(), ruler_before: Vec::new() };
    let (mut y, mut limit) = (0.0f32, p);
    for &h in heights {
        let mut ruler = None;
        if y + h > limit - band {
            ruler = Some(limit);
            y = limit - 1.0;
            limit += p;
        }
        out.tops.push(y);
        out.ruler_before.push(ruler);
        y += h;
    }
    let (mut y, mut limit) = (0.0f32, p);
    for &h in heights {
        out.bg_tops.push(y);
        y += h;
        if y > limit - band {
            y = limit - 1.0 + h;
            limit += p;
        }
    }
    out
}

/// The oscillogram part of a job: the view's client width, the page height
/// in client px (`P_int`) and the number of slices.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OscPlan {
    pub client_w: f32,
    pub page_h: f32,
    pub pages: usize,
    /// The channel-area scale (item 35) the page is laid out at: the screen's, or 1.0 under «Print at 100 %». The
    /// display scale never enters (#395).
    pub zoom: f32,
    /// The panel width the user dragged, at 100 %; `None`: the automatic width (always under «Print at 100 %»).
    pub panel_w: Option<f32>,
    /// Whether the lanes' own height factors count (not under «Print at 100 %»).
    pub lane_factors: bool,
}

/// A print job: the document, the device, the page setup, the page queue
/// and the oscillogram plan.
#[derive(Debug, Clone)]
pub struct Job {
    pub di: usize,
    pub dev: Device,
    /// The resolution the diagram pages take their scale from — the
    /// printer's (`m_hAttribDC`), also in the preview.
    pub attrib_dpi: f32,
    pub setup: PageSetup,
    pub pages: Vec<PageKind>,
    pub plan: OscPlan,
}

/// The header's record name: the path after its last
/// separator with exactly four characters cut off the end (the extension
/// with its dot, whatever its length); empty without a path.
pub fn header_name(path: Option<&std::path::Path>) -> String {
    let Some(name) = path.and_then(|p| p.file_name()) else { return String::new() };
    let chars: Vec<char> = name.to_string_lossy().chars().collect();
    chars[..chars.len().saturating_sub(4)].iter().collect()
}

/// The footer line (the header's texts are the `print-header-*` keys): the program's own
/// name, nothing else, in the interface language.
pub(crate) fn report_line() -> String {
    tr("print-footer")
}

/// The most pixels the supersampled raster of a whole slice more than four times taller than wide may have, over all
/// its bands (time, not memory: about eight bands). A margin rectangle a few pixels wide plans a slice thousands of
/// times taller than the page; past this the supersampling gives way below a pixel a point.
const SLICE_RASTER_MAX_PX: f32 = 128_000_000.0;

/// The supersampling of the slice drawn at `k` px a point (< 1: drawn at about a pixel a point and shrunk keeping
/// ink): `⌈1 / k⌉`, but for a slice taller than four times its width never more than keeps its raster within
/// [`SLICE_RASTER_MAX_PX`].
fn slice_oversample(size: Vec2, k: f32) -> f32 {
    let ss = (1.0 / k).ceil();
    // Only the pathological aspect is capped (a slice more than four times taller than wide: a margin rectangle a few
    // pixels wide). A sheet's slice is about R's own pixel area at any view width, so it keeps `⌈1 / k⌉`.
    if size.y <= 4.0 * size.x {
        return ss;
    }
    let area = (size.x * size.y * k * k).max(1.0);
    ss.min((SLICE_RASTER_MAX_PX / area).sqrt().floor().max(1.0))
}

/// The resolution of the previews (ours, the print window's and the page setup's sample): a page is laid out on its
/// sheet at this many pixels an inch, then shrunk to the pixels shown (`preview_pixels`).
pub const PREVIEW_DPI: f32 = 110.0;
/// The resolution the page-setup sample's page is laid out at before it is shrunk into the sample (the preview's).
#[cfg_attr(not(windows), allow(dead_code))]
const MINIATURE_DPI: f32 = PREVIEW_DPI;

/// The header/footer font: Inter, an em of 10 px so a line (1.21 em) is about a 12 px cell (`T` below is the line
/// pitch).
const DECOR_FONT: FontId = FontId::proportional(10.0);
/// The header/footer line pitch `T` (≈ the cell height of that font).
const T: f32 = 12.0;

#[cfg(test)]
use crate::raster::{slice_band_rows, SLICE_BAND_PX};

// Preview sheets laid out on this thread (a test counts them to see that every preview takes the one path).
#[cfg(test)]
thread_local! {
    pub static PREVIEW_SHEETS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

// Pages rendered on this thread (a test counts them to see when a print job renders its pages).
#[cfg(test)]
thread_local! {
    pub static PAGES_RENDERED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

impl App {
    /// The oscillogram plan of document `di` for a device.
    pub fn osc_plan(&self, di: usize, dev: &Device, setup: &PageSetup) -> OscPlan {
        // A page is laid out at the display scale 100 %, whatever the screen's, and at the screen's channel-area scale,
        // panel width and lane heights unless «Print at 100 %» is on (#395).
        let (zoom, panel_w, lane_factors) = if setup.at_100 { (1.0, None, false) } else { (self.area_zoom, self.docs[di].panel_w, true) };
        crate::dpi::with_dpi_zoom(96, zoom, || self.osc_plan_100(di, dev, setup, OscPlan { client_w: 0.0, page_h: 0.0, pages: 0, zoom, panel_w, lane_factors }))
    }

    fn osc_plan_100(&self, di: usize, dev: &Device, setup: &PageSetup, scale: OscPlan) -> OscPlan {
        let d = &self.docs[di];
        let rmar = dev.margin_rect(setup);
        let k = dev.k();
        let band = lanes::band_h(d);
        let mut rows = lanes::lane_layout_with(d, scale.lane_factors);
        // The view's client width, the vertical bar left out (`GetClientRect`, as #47 / #250 on screen): the bar the view
        // would have at 100 %. The whole layout of the screen (both bars, the panel, the visible samples) is asked again
        // here at display scale 100 % (`with_dpi_zoom`) from the view's full rectangle alone, so neither bar the screen shows, at its display
        // and channel-area scale, changes the printed page.
        let from_view = self.geo.view_rects.filter(|(full, _)| full.width() > 1.0).map(|(full, _)| {
            let content: f32 = rows.iter().map(|r| r.h).sum();
            let left_w = crate::laneheader::panel_width_set(d, full.width(), scale.panel_w);
            let (_, vbar) = lanes::view_bars(full, content, band, d.osc.sample_count(), left_w, d.xscale.unwrap_or(1.0));
            full.width() - if vbar { lanes::scroll_w() } else { 0.0 }
        });
        let client_w = match from_view {
            Some(w) if w >= 1.0 => w,
            _ if self.client_width() > 1.0 => self.client_width(),
            _ => 1000.0,
        };
        let (w_scr, h_scr) = ((rmar.width() / k).floor().max(1.0), (rmar.height() / k).floor().max(1.0));
        let r = w_scr / client_w;
        let page_h = (h_scr / r).floor().max(1.0);
        cap_lanes(&mut rows, band, page_h);
        let heights: Vec<f32> = rows.iter().map(|r| r.h).collect();
        OscPlan { client_w, page_h, pages: osc_page_count(&heights, band, page_h), ..scale }
    }

    /// The job of document `di` for its print ticks.
    pub fn print_job(&self, di: usize, dev: Device, setup: PageSetup) -> Job {
        self.print_job_ticked(di, dev, setup, self.docs[di].print_ticks)
    }

    /// The job of document `di` for `ticks`.
    fn print_job_ticked(&self, di: usize, dev: Device, setup: PageSetup, ticks: [bool; 5]) -> Job {
        let plan = self.osc_plan(di, &dev, &setup);
        // The copies shown, in their order.
        let copies: Vec<PaneId> = self.dock.docks.ids().filter(|&p| p.n != 0 && self.panes.visible(p)).collect();
        Job { di, dev, attrib_dpi: dev.dpi, setup, pages: page_queue(ticks, plan.pages, &copies), plan }
    }

    /// The print window's job (Windows, #263 §4.3): document `serial` (`None`: gone) on the window's page `dev` (its
    /// paper, orientation and resolution, `printmath::ticket_device`), the page setup's `margins` inside it, the
    /// toggles' `ticks` and «Print at 100 %» (`at_100`).
    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn window_job(&self, serial: u64, dev: Device, margins: [i32; 4], at_100: bool, ticks: [bool; 5]) -> Option<Job> {
        let di = self.docs.iter().position(|d| d.serial == serial)?;
        let setup = PageSetup { margins, portrait: dev.sheet_mm.0 <= dev.sheet_mm.1, at_100 };
        Some(self.print_job_ticked(di, dev, setup, ticks))
    }

    /// Page `idx` of the print window's `job` as its live preview shows it, exactly `want` px (w, h) of the whole
    /// sheet (#263 §4.3): the job with only its device changed — the same sheet at the previews' 110 dpi, or at the
    /// wanted resolution when that is finer (nothing is enlarged), its slicing and diagram scale the print's — the
    /// page as it prints (`preview = false`), rasterised and brought to the wanted size by the previews' one display
    /// path ([`preview_pixels`]). A white sheet when the document is gone or the job has no such page (nothing ticked).
    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn window_preview(&mut self, serial: u64, job: &Job, idx: usize, want: [usize; 2]) -> Canvas {
        let want = [want[0].max(1), want[1].max(1)];
        let Some(di) = self.docs.iter().position(|d| d.serial == serial).filter(|_| idx < job.pages.len()) else { return Canvas::white(want[0], want[1]) };
        let mut j = job.clone();
        j.di = di;
        let fonts = self.print.fonts.clone();
        self.preview_canvas(&fonts, &j, idx, false, want)
    }

    /// Page `idx` of `job` as a preview shows it, exactly `want` px (w, h) of the whole sheet: the one raster path of
    /// the three previews (ours, the print window's, the page setup's sample; #263 §2.6, #334): [`App::preview_sheet`]
    /// at [`layout_dpi`] brought to exactly `want` by [`preview_pixels`]. A white sheet when the job has no such page.
    pub fn preview_canvas(&mut self, fonts: &egui::FontDefinitions, job: &Job, idx: usize, preview: bool, want: [usize; 2]) -> Canvas {
        let want = [want[0].max(1), want[1].max(1)];
        let dpi = layout_dpi(job, want);
        match self.preview_sheet(fonts, job, idx, preview, dpi, sheet_ss(job, want, dpi)) {
            Some(sheet) => preview_pixels(&sheet, want),
            None => Canvas::white(want[0], want[1]),
        }
    }

    /// Page `idx` of `job` laid out at `dpi` (the job with only its device changed: its slicing and diagram scale the
    /// print's, the header, footer and frame at their device-pixel places), anti-aliased ([`Scene::rasterise_smooth`]:
    /// no pen thinner than a pixel of this layout, supersampled `ss` times, see [`sheet_ss`], and averaged) and placed on its sheet. Independent of the
    /// size shown, so a preview that is resized keeps it and only re-averages ([`preview_pixels`]). `None` when the job
    /// has no such page.
    pub fn preview_sheet(&mut self, fonts: &egui::FontDefinitions, job: &Job, idx: usize, preview: bool, dpi: f32, ss: usize) -> Option<Canvas> {
        if idx >= job.pages.len() {
            return None;
        }
        #[cfg(test)]
        PREVIEW_SHEETS.with(|c| c.set(c.get() + 1));
        let mut j = job.clone();
        j.dev = job.dev.at_dpi(dpi);
        let ss = ss.min(smooth_factor([j.dev.w, j.dev.h]));
        Some(self.smooth_page(fonts, &j, idx, preview, ss).on_sheet(&j.dev))
    }

    /// Page `idx` of `job` anti-aliased at `ss` times its device's resolution, averaged back to it
    /// ([`Scene::rasterise_smooth`]): the page's layers captured without crisp pens and with the series as smooth
    /// paths (the vector print's shapes), drawn by the raster target.
    pub fn smooth_page(&mut self, fonts: &egui::FontDefinitions, job: &Job, idx: usize, preview: bool, ss: usize) -> Canvas {
        raster::smooth(|| scene::with_vector(|| self.page_layers(fonts, job, idx, preview, Target::Raster)).rasterise_smooth(ss))
    }

    /// Page `idx` of the print window's `job` for the print control (#263 §4.3): its vector scene, the document found
    /// by `serial` (`None`: gone); a job with nothing ticked prints one white sheet.
    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn window_scene(&mut self, serial: u64, job: &Job, idx: usize) -> Option<Scene> {
        let di = self.docs.iter().position(|d| d.serial == serial)?;
        if job.pages.is_empty() {
            return Some(Scene::white(job.dev.w, job.dev.h, job.dev.dpi));
        }
        let mut j = job.clone();
        j.di = di;
        let fonts = self.print.fonts.clone();
        Some(self.page_scene(&fonts, &j, idx.min(j.pages.len() - 1), false, Target::Vector))
    }

    /// Paint oscillogram slice `slice` of the stacked print image (the view's
    /// `Draw` in print mode) on a `client_w` × `page_h` screen (or the band of it from `y_off` down).
    fn paint_osc_slice(&self, ctx: &egui::Context, di: usize, plan: &OscPlan, slice: usize, y_off: f32) {
        crate::dpi::with_dpi_zoom(96, plan.zoom, || self.paint_osc_slice_100(ctx, di, plan, slice, y_off))
    }

    fn paint_osc_slice_100(&self, ctx: &egui::Context, di: usize, plan: &OscPlan, slice: usize, y_off: f32) {
        let doc = &self.docs[di];
        let painter = ctx.layer_painter(egui::LayerId::background());
        // `y_off`: the band's top within the slice, when the slice is drawn in bands.
        let dy = -(slice as f32) * plan.page_h - y_off;
        let total = plan.pages as f32 * plan.page_h;
        let mut rows: Vec<Row> = lanes::lane_layout_with(doc, plan.lane_factors);
        let left_w = crate::laneheader::panel_width_set(doc, plan.client_w, plan.panel_w);
        let n = doc.osc.sample_count();
        let (x0, right) = (0.0, plan.client_w);
        let left = x0 + left_w;
        // The first sample as the view holds it, no clamp of its own (the bar keeps it in range on screen). It can lie
        // past the print width's last screenful when the print's client width differs.
        let first = doc.first.min(n.saturating_sub(1));
        let band = lanes::band_h(doc);
        cap_lanes(&mut rows, band, plan.page_h);
        let heights: Vec<f32> = rows.iter().map(|r| r.h).collect();
        let paged = paged_tops(&heights, band, plan.page_h);
        let tops: Vec<f32> = paged.tops.iter().map(|t| t + dy).collect();
        let fr = LaneFrame::new(doc, rows, tops, LanePlace { first, x0, left, right, top: dy, ruler_bottom: dy + total });
        let LaneFrame { rows, tops, ranges, v_bottom, ruler_top, .. } = &fr;
        let (v_bottom, ruler_top) = (*v_bottom, *ruler_top);
        let image = Rect::from_min_max(Pos2::new(x0, dy), Pos2::new(right, dy + total));
        let lp = painter.with_clip_rect(image);
        let pp = painter.with_clip_rect(Rect::from_min_max(Pos2::new(left, dy), Pos2::new(right, dy + total)));
        painter.rect_filled(image, 0.0, Color32::WHITE);
        // Flat white like the screen: no alternating background, no selected highlight.
        let grid_bottom = ruler_top;
        if doc.show_grid {
            // On the labelled ticks of the page's own scale, as on the screen.
            for x in fr.time.grid() {
                painter.vline(x, dy..=grid_bottom, Stroke::new(1.0f32, crate::theme::GRID));
            }
        }
        painter.vline(left, dy..=grid_bottom, Stroke::new(1.0f32, crate::theme::LANE_BORDER));
        // The lane borders after the grid: the black border lies over the grey grid lines (#454), as on the screen; the
        // divider is the borders' colour.
        // A lane that ends right at a ruler's / the band's top line leaves that line as the one rule under it, `lw` thick.
        let lw = g::line_w();
        let mut rules: Vec<f32> = paged.ruler_before.iter().flatten().map(|b| g::px_at(dy + b - g::ruler_h(), lw)).collect();
        rules.push(g::px_at(fr.plot_bottom, lw));
        for (li, r) in rows.iter().enumerate() {
            let y = tops[li] + r.h - 1.0;
            if !rules.iter().any(|&ry| OscView::border_merges(y, 1.0, ry, lw, 1.0)) {
                lp.hline(x0..=right, y, Stroke::new(1.0f32, lanes::border_color(doc, rows, tops, li)));
            }
        }
        let ov = fr.osc_view(true, None);
        for (li, r) in rows.iter().enumerate() {
            if let Some(bottom) = paged.ruler_before[li] {
                ov.ruler(&painter, dy + bottom, right, g::ruler_h());
            }
            ov.row(&lp, &pp, r, tops[li], ranges[li]);
        }
        ov.ruler(&painter, fr.ruler_bottom, right, band);
        if doc.diff_band {
            ov.band(&painter, ruler_top, right, doc.show_grid);
        }
        painter.vline(left, dy..=ruler_top, Stroke::new(1.0f32, crate::theme::LANE_BORDER));
        ov.vizirs(&painter, dy, v_bottom, true);
        // Horizontal visors: as on screen (lines and the out-of-view labels), down to `plot_bottom`, the difference band's
        // top when it is on (#509).
        let ys = [0, 1].map(|j| (doc.hviz[j].shown, fr.hviz_row(j)));
        lanes::paint_hvizirs(&painter, (x0, left, right), (dy, fr.plot_bottom), ys);
        // Comments over the whole image's plot area.
        // The element under the pointer prints selected (the same Draw).
        fr.with_comment_geo(&|k| ov.x_of(k), |cgeo| crate::comments::paint(&pp, &doc.comments, doc.comment_hot, cgeo));
    }

    /// The header and footer of page `idx` of the
    /// job, painted around the margin rectangle `r` (screen px).
    fn paint_decor(&self, ctx: &egui::Context, job: &Job, r: Rect, idx: usize) {
        let d = &self.docs[job.di];
        let (k, cur, count) = (job.dev.k(), idx + 1, job.pages.len());
        let p = ctx.layer_painter(egui::LayerId::background());
        let black = Color32::BLACK;
        // The mark's slot 50 × 42 just above R (left empty: the header's text keeps its place), the light band behind the header.
        let (logo_w, logo_h) = (50.0, 42.0);
        let logo_top = r.top() - logo_h - 0.5;
        p.rect_filled(Rect::from_min_max(Pos2::new(r.left(), logo_top), Pos2::new(r.right(), logo_top + logo_h - 1.0 / k)), 0.0, Color32::from_rgb(243, 246, 250));
        let x = r.left() + logo_w + 100.0 / k;
        let stem = header_name(d.path.as_deref());
        let t = &d.osc.time;
        let dur = t.last().copied().unwrap_or(0.0) - t.first().copied().unwrap_or(0.0);
        let s = &d.osc.stamps;
        // Three single-line DrawTexts, each clipped to its own 0.9T rect. T is a fixed pitch on every page: the
        // print window has no printer DC to measure a font on, and a fixed pitch keeps the print and its preview
        // the same.
        let line = |i: f32| p.with_clip_rect(Rect::from_min_max(Pos2::new(x, logo_top + i * 0.9 * T), Pos2::new(r.right(), logo_top + (i + 1.0) * 0.9 * T)));
        lanes::bold_text(&line(0.0), Pos2::new(x, logo_top), &tr_args("print-header-name", &[("name", stem.as_str().into())]), DECOR_FONT, black);
        let line2 = tr_args("print-header-times", &[("date", s.start_date.as_str().into()), ("time", s.start_time.as_str().into()), ("duration", fvb_core::views::fmt_g(dur).into())]);
        line(1.0).text(Pos2::new(x, logo_top + 0.9 * T), Align2::LEFT_TOP, line2, DECOR_FONT, black);
        let line3 = tr_args("print-header-station", &[("station", d.osc.station.trim_end().into()), ("device", d.osc.device.as_str().into())]);
        line(2.0).text(Pos2::new(x, logo_top + 1.8 * T), Align2::LEFT_TOP, line3, DECOR_FONT, black);
        // Footer: the page number only in jobs of two or more pages (at the
        // right), then
        // the report line centred.
        if count > 1 {
            // At R's right edge.
            p.text(Pos2::new(r.right(), r.bottom() + T), Align2::RIGHT_TOP, cur.to_string(), DECOR_FONT, black);
        }
        let width = |s: &str| ctx.fonts(|f| f.layout_no_wrap(s.to_string(), DECOR_FONT, black).size().x);
        let report = report_line();
        let x = r.center().x - width(&report) / 2.0;
        let y = r.bottom() + 2.0 * T;
        p.text(Pos2::new(x, y), Align2::LEFT_TOP, report, DECOR_FONT, black);
    }

    /// Render page `idx` of a job: its scene on the raster target (the picture the previews and, until the vector
    /// printing replaces them, the GDI / PDF / CUPS pages show).
    #[cfg(test)]
    pub fn render_page(&mut self, fonts: &egui::FontDefinitions, job: &Job, idx: usize, preview: bool) -> Canvas {
        self.page_scene(fonts, job, idx, preview, Target::Raster).rasterise()
    }

    /// The job's pages as one vector PDF (design of #263, §2.5): each page's scene on the vector target walked into the
    /// writer and dropped, so only one page's shapes live at a time. A job with nothing ticked is one empty sheet.
    #[cfg_attr(windows, allow(dead_code))]
    pub fn job_pdf(&mut self, fonts: &egui::FontDefinitions, job: &Job) -> Result<Vec<u8>, String> {
        let all: Vec<usize> = (0..job.pages.len()).collect();
        self.job_pdf_pages(fonts, job, &all)
    }

    /// [`job_pdf`] with only the pages `which` (0-based indices of the job, in order; one past the job's end is left
    /// out): each keeps its own number in the header and footer. Nothing taken is one empty sheet.
    pub fn job_pdf_pages(&mut self, fonts: &egui::FontDefinitions, job: &Job, which: &[usize]) -> Result<Vec<u8>, String> {
        let mut pdf = crate::pdfout::Writer::new(&job.dev);
        for &i in which.iter().filter(|&&i| i < job.pages.len()) {
            pdf.page(&self.page_scene(fonts, job, i, false, Target::Vector));
        }
        pdf.finish()
    }

    /// Page `idx` of a job as a [`Scene`] (design of #263, §2.1): the header and footer, the oscillogram slice or the
    /// diagram, the frame round R, each a layer with its own scale, offset and clip. `Target::Raster` layers rasterise
    /// to today's page; `Target::Vector` ones keep their shapes only and the painters emit geometry (`scene::vector`).
    pub fn page_scene(&mut self, fonts: &egui::FontDefinitions, job: &Job, idx: usize, preview: bool, target: Target) -> Scene {
        if target == Target::Vector {
            scene::with_vector(|| self.page_layers(fonts, job, idx, preview, target))
        } else {
            self.page_layers(fonts, job, idx, preview, target)
        }
    }

    fn page_layers(&mut self, fonts: &egui::FontDefinitions, job: &Job, idx: usize, preview: bool, target: Target) -> Scene {
        #[cfg(test)]
        PAGES_RENDERED.with(|c| c.set(c.get() + 1));
        let (dev, plan) = (&job.dev, &job.plan);
        let k = dev.k();
        let rdev = dev.margin_rect(&job.setup);
        let r_scr = Rect::from_min_max(rdev.min / k, rdev.max / k);
        let page_scr = Vec2::new(dev.w as f32 / k, dev.h as f32 / k);
        let size = (dev.w, dev.h);
        let mut scene = Scene::white(dev.w, dev.h, dev.dpi);
        if target == Target::Vector {
            scene.fonts = scene::font_bytes(fonts);
        }
        let flat = (target == Target::Raster).then(RasterParts::flat);
        let decor = |app: &App| raster::capture(page_scr, k, 1.0, fonts, |ctx| app.paint_decor(ctx, job, r_scr, idx));
        let (rw, rh) = (rdev.width().max(1.0) as usize, rdev.height().max(1.0) as usize);
        match job.pages[idx] {
            // A margin rectangle with no width or height has no slice (an empty R holds no picture).
            PageKind::Osc(_) if rdev.width() < 1.0 || rdev.height() < 1.0 => scene.layers.push(decor(self)),
            PageKind::Osc(slice) => {
                scene.layers.push(decor(self));
                scene.layers.push(scene::flat(flat.as_ref(), size, vec![egui::Shape::rect_filled(Rect::from_min_size(rdev.min, Vec2::new(rw as f32, rh as f32)), 0.0, Color32::WHITE)]));
                // The slice at `ppp` px a point, printed as vector (sharp at any printer resolution).
                let ppp = rw as f32 / plan.client_w;
                let size_pt = Vec2::new(plan.client_w, plan.page_h);
                // Shrunk below a pixel a point (the preview): drawn at about a pixel a point and shrunk keeping ink.
                // GDI draws every line at the scale shown in its full colour; a pixel-centre test would drop the thin
                // ones in a beat pattern, an average would pale them.
                let ss = if ppp < 1.0 { slice_oversample(size_pt, ppp) } else { 1.0 };
                let this = &*self;
                let mut layer = raster::capture(size_pt, ppp, ss, fonts, |ctx| this.paint_osc_slice(ctx, job.di, plan, slice, 0.0));
                layer.offset = rdev.min.to_vec2();
                layer.clip = Some(rdev);
                scene.layers.push(layer);
                scene.layers.push(scene::flat(flat.as_ref(), size, frame_shapes(rdev, size)));
            }
            PageKind::Diagram(pane) => {
                // The painter at the integer scale ⌊printer dpi / 96⌋ into all of R, with its print branches, laid out at
                // display scale 100 % whatever the screen's (#370: `with_dpi_zoom`, as the channel pages; the diagrams
                // never take the channel-area scale). The preview takes the printer's scale too: the page laid out as
                // on paper, then shown at the preview's resolution.
                let s = diagram_scale(job.attrib_dpi);
                // The live panes the page reads (the frequency page tiles by its pane's size) at 100 %, as the page is laid out: their screen sizes over the display scale.
                // Kept aside for the page (`with_print_panes`, restored on any exit, a panic too), the live list untouched.
                let k_screen = crate::dpi::k();
                // A window with its tables beside the diagram counts whole.
                let whole = |p: PaneId, r: Rect| self.insts.get(p).and_then(|i| i.content).unwrap_or(r);
                let panes_100: Vec<(PaneId, Rect)> = self.geo.pane_canvas.iter().map(|&(p, r)| (p, whole(p, r))).map(|(p, r)| (p, if k_screen == 1.0 { r } else { Rect::from_min_size(r.min / k_screen, (r.size() / k_screen).round()) })).collect();
                let to_printer = job.attrib_dpi / dev.dpi;
                let page = (!preview).then(|| rdev.min.to_vec2() * to_printer / s);
                let size_r = Vec2::new(rw as f32, rh as f32) * to_printer / s;
                let kd = s / to_printer;
                // The vector and frequency pages paint into the page DC with no
                // clip (their painters set none): on a real print what runs past
                // R — the vector legend that does not fit (it starts at the
                // page's own 6s) or the frequency separators — lands on the
                // sheet (#191). So the layer is the whole sheet with R at `o`.
                let sheet = page.filter(|_| matches!(pane.kind, Pane::Vector | Pane::Frequency));
                // The diagram is painted before the header and footer: the decor stays over it outside R (it paints
                // nothing inside), R is the diagram's.
                let layer = if let Some(o) = sheet {
                    let whole = Vec2::new(dev.w as f32, dev.h as f32) * to_printer / s;
                    let r = Rect::from_min_size(Pos2::new(o.x, o.y), size_r);
                    // GDI's pens: none under a device pixel, unfeathered.
                    let panes = panes_100.clone();
                    crate::dpi::with_dpi_zoom(96, 1.0, || crate::diagram_ui::with_print_panes(panes, || {
                        crate::diagram_ui::with_print_scale(Some(s), page, || crate::diagram_ui::with_print_rect(Some(r), || crate::diagram_ui::with_pixel(1.0 / kd, || raster::crisp(|| self.capture_diagram(fonts, job.di, pane, whole, kd)))))
                    }))
                } else {
                    // GDI's pens: none under a device pixel, unfeathered.
                    let panes = panes_100.clone();
                    let mut l = crate::dpi::with_dpi_zoom(96, 1.0, || crate::diagram_ui::with_print_panes(panes, || crate::diagram_ui::with_print_scale(Some(s), page, || crate::diagram_ui::with_pixel(1.0 / kd, || raster::crisp(|| self.capture_diagram(fonts, job.di, pane, size_r, kd))))));
                    l.offset = rdev.min.to_vec2();
                    l.clip = Some(rdev);
                    l
                };
                scene.layers.push(layer);
                scene.layers.push(decor(self));
            }
        }
        if target == Target::Vector {
            // Walked from the shapes alone: the egui contexts and textures go.
            for l in &mut scene.layers {
                l.raster = None;
            }
        }
        scene
    }

    /// The page-setup sample's picture (`pagesetup_win`, #263 / U8): page 1 of the document with `serial`, laid out
    /// on `paper` (portrait mm and hardware margins; the sheet turned by `setup`'s orientation) with `setup`'s
    /// margins at the preview's 110 dpi, brought to exactly `want` px by the previews' one display path
    /// ([`preview_pixels`]). `None` when the document is gone.
    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn miniature(&mut self, serial: u64, setup: PageSetup, paper: &crate::spool::Paper, want: [usize; 2]) -> Option<Canvas> {
        let di = self.docs.iter().position(|d| d.serial == serial)?;
        let dev = Device::printable(setup.oriented(paper.mm), setup.oriented_margins(paper.margins), MINIATURE_DPI);
        let job = self.print_job(di, dev, setup);
        let fonts = self.print.fonts.clone();
        Some(self.preview_canvas(&fonts, &job, 0, true, [want[0].max(1), want[1].max(1)]))
    }

    /// A diagram page: the pane's own painter into R, at the
    /// printer/screen scale.
    /// Copy's picture of the oscillogram view: the screen
    /// painter over the view's client rect (no scroll bars, no popups) at
    /// the screen's resolution — what Copy blits into its EMF.
    pub fn view_picture(&mut self) -> Option<Canvas> {
        let (full, client) = self.geo.view_rects?;
        let fonts = self.print.fonts.clone();
        let saved = (self.lane_menu.take(), self.drags.rename_edit.take(), self.drags.level_edit.take());
        let ppp = self.geo.ppp;
        let img = raster::render(full.size(), ppp, Some(&fonts), |ctx| {
            egui::CentralPanel::default().frame(egui::Frame::none()).show(ctx, |ui| self.lanes_ui(ui));
        });
        (self.lane_menu, self.drags.rename_edit, self.drags.level_edit) = saved;
        self.geo.view_rects = Some((full, client));
        Some(crop(&img, (client.width() * ppp).round() as usize, (client.height() * ppp).round() as usize))
    }

    /// Copy's picture of a diagram: its window (the canvas,
    /// no toolbar or property grid) as last drawn, at the screen's
    /// resolution.
    pub fn diagram_picture(&mut self, pane: PaneId) -> Option<Canvas> {
        let canvas = self.geo.pane_canvas.iter().chain(&self.geo.canvas_memo).find(|(p, _)| *p == pane)?.1;
        // A window with its tables beside the diagram: as large as both.
        let rect = self.insts.get(pane).and_then(|i| i.content).unwrap_or(canvas);
        let (di, fonts, ppp) = (self.active?, self.print.fonts.clone(), self.geo.ppp);
        Some(self.render_diagram(&fonts, di, pane, rect.size(), ppp))
    }

    /// A press in a diagram window gives its pane the focus, a press in a
    /// circle / differential property grid gives the grid the focus, a
    /// press in the oscillogram view takes it back (copy follows the
    /// focus).
    pub fn track_copy_focus(&mut self, ctx: &egui::Context) {
        if self.slots.modal_up {
            return;
        }
        let Some(p) = ctx.input(|i| if i.pointer.any_pressed() { crate::lanes::press_pos(i) } else { None }) else { return };
        // A slid-out pane lies over the rest: a press on it (egui's top
        // layer there) reaches only its own windows; a press on a menu or
        // another popup reaches no pane under it; elsewhere the topmost
        // pane window (floating ones drawn after the docked).
        let top = ctx.layer_id_at(p);
        let panes = self.pane_keys();
        let slid = top.and_then(|l| crate::views::slid_pane_unit(l, &panes));
        let popup = slid.is_none() && top.is_some_and(|l| l.order >= egui::Order::Foreground);
        let editor = top.is_some_and(|l| self.inline_edit_layers().contains(&Some(l)));
        let [c0, c1, g0, g1] = match slid {
            Some(u) => self.geo.slid_ranges.at(u).unwrap_or([0; 4]),
            None if popup => [0; 4],
            None => [0, self.geo.pane_canvas.len(), 0, self.geo.pane_grid.len()],
        };
        // A floating pane's window on top there: its own diagram or grid,
        // else (caption, tab strip, toolbar) the press keeps the focus
        // where it is — it is a window of its own, not the view under it.
        let on_float = if slid.is_none() && !popup { top.and_then(|l| crate::views::floating_pane_unit(l, &panes)) } else { None };
        // The frame's own windows lie under any pane window or popup: a
        // press on the merge bar's combo box or buttons or the tab list's
        // button gives that window the focus (no untitled child: copy takes
        // the view's picture and the document); on a document's tab, the
        // view's.
        if slid.is_none() && !popup && on_float.is_none() {
            if self.geo.focus_other.iter().any(|r| r.contains(p)) {
                self.chrome.copy_focus = CopyFocus::Other;
                return;
            }
            if self.geo.doc_tab_rects.iter().any(|r| r.contains(p)) {
                self.chrome.copy_focus = CopyFocus::View;
                return;
            }
        }
        let own = |pane: PaneId| on_float.is_none_or(|u| self.dock.docks.members(u).any(|m| m == pane));
        if let Some(&(pane, _)) = self.geo.pane_canvas[c0..c1].iter().rev().find(|(q, r)| own(*q) && r.contains(p)) {
            self.chrome.copy_focus = CopyFocus::Diagram(pane);
        } else if self.geo.pane_grid[g0..g1].iter().map(|(_, r)| r).any(|r| r.contains(p) && on_float.is_none_or(|u| self.dock.docks[u].float_rect.is_some_and(|f| f.contains_rect(*r)))) {
            // The grid's group: the slid-out one, else the floating window
            // or docked group it lies in (floating ones over the docked).
            let floating = |u: PaneId| self.dock.docks[u].float_rect.filter(|_| self.dock.docks[u].place == crate::docking::Place::Floating);
            let owner = slid
                .or_else(|| panes.iter().map(|&(u, _)| u).find(|&u| floating(u).is_some_and(|r| r.contains(p))))
                .or_else(|| panes.iter().map(|&(u, _)| u).find(|&u| self.geo.dock_rects.at(u).is_some_and(|r| r.contains(p))));
            // The grid is its group's front pane's (circle or differential).
            if let Some(pane) = owner.and_then(|u| self.panes.front(self.dock.docks.members(u))) {
                self.chrome.copy_focus = CopyFocus::Grid(pane);
            }
        } else if slid.is_none() && on_float.is_none() && (!popup || editor) && self.geo.view_rects.is_some_and(|(full, _)| full.contains(p)) {
            // A menu or a combo box's list takes no focus (the window that
            // has it keeps it); the lane's rename box and the level editor
            // are windows of the view.
            self.chrome.copy_focus = CopyFocus::View;
        }
    }

    /// A menu, a popup or a list is open in `ctx`'s window. (The boxes a name and a level are typed in are layers too.)
    pub(crate) fn menu_up(&self, ctx: &egui::Context) -> bool {
        let edits = self.inline_edit_layers();
        self.menu_layers(ctx).into_iter().any(|l| !edits.contains(&Some(l)))
    }

    /// The layers of the boxes open in the view: a lane's name and a level line's value being typed.
    fn inline_edit_layers(&self) -> [Option<egui::LayerId>; 2] {
        let at = |name: &str, i: usize| egui::LayerId::new(egui::Order::Foreground, egui::Id::new(name).with(i));
        [self.drags.rename_edit.as_ref().map(|e| at("fv_rename", e.0)), self.drags.level_edit.as_ref().map(|e| at("fv_level_edit", e.0))]
    }

    /// The menus, popups and lists of `ctx`'s window shown in this pass or the last: its foreground layers that are no
    /// pane's. (A pane that slides out on hover is a foreground layer too, without a press: not a menu.)
    pub(crate) fn menu_layers(&self, ctx: &egui::Context) -> Vec<egui::LayerId> {
        let panes = self.pane_keys();
        ctx.memory(|m| m.areas().visible_layer_ids().into_iter().filter(|l| l.order == egui::Order::Foreground && !crate::views::is_floating_pane_layer(*l, &panes) && crate::views::slid_pane_unit(*l, &panes).is_none() && !crate::views::is_pane_chrome_layer(*l, &panes)).collect())
    }

    /// A press on the ribbon or the status bar takes no
    /// focus (#186): a frame control that held the
    /// keyboard (the merge bar's combo or buttons, the ▾) keeps it, so its keys
    /// still reach it; egui drops the focus of a widget at any press elsewhere.
    pub fn keep_key_focus(&mut self, ctx: &egui::Context) {
        // The menus now and last frame: one that appeared while a frame control
        // holds the keyboard is a menu the press opened, which has the keys.
        let panes = self.pane_keys();
        let now = self.menu_layers(ctx);
        let appeared = now.iter().any(|l| !self.chrome.fg_prev.contains(l));
        self.chrome.fg_prev = now;
        let Some(owner) = self.chrome.key_owner else { return };
        // Called after the dialogs of this frame are drawn. A modal dialog takes the keyboard (the
        // view gets it back on close): the frame control behind it lets go of it, whatever opened the
        // dialog.
        // The frame control's own list (the merge combos', the ▾'s) is not a menu of the ribbon's.
        let own_list = self.mdi.doc_list_open || ["merge_method", "merge_ch1", "merge_ch2"].iter().any(|n| ctx.data(|d| d.get_temp::<bool>(egui::Id::new(*n).with("open"))).unwrap_or(false));
        if self.slots.modal_up || crate::dialogs::window_up(ctx, &panes) || (appeared && !own_list) {
            ctx.memory_mut(|m| m.surrender_focus(owner));
            return;
        }
        let Some(p) = ctx.input(|i| if i.pointer.any_pressed() { crate::lanes::press_pos(i) } else { None }) else { return };
        if self.geo.keep_focus_rects.iter().any(|r| r.contains(p)) && ctx.memory(|m| m.focused()) != Some(owner) {
            ctx.memory_mut(|m| m.request_focus(owner));
        }
    }

    /// The group holding the keyboard focus, if a pane's window or one in
    /// it has it.
    pub fn focus_group(&self) -> Option<PaneId> {
        match self.chrome.copy_focus {
            CopyFocus::View | CopyFocus::Other => None,
            CopyFocus::Diagram(u) | CopyFocus::Grid(u) | CopyFocus::Pane(u) => Some(self.dock.docks.host(u)),
        }
    }

    /// A diagram's own painter over `size` points at `k` px a point, as one canvas (Copy's picture).
    fn render_diagram(&mut self, fonts: &egui::FontDefinitions, di: usize, pane: PaneId, size: Vec2, k: f32) -> Canvas {
        self.with_diagram_pane(di, |app| raster::render(size, k, Some(fonts), |ctx| app.paint_diagram(ctx, pane)))
    }

    /// The same as a scene layer (the page's diagram): captured at `k` px a point, placed by the caller.
    fn capture_diagram(&mut self, fonts: &egui::FontDefinitions, di: usize, pane: PaneId, size: Vec2, k: f32) -> Layer {
        self.with_diagram_pane(di, |app| raster::capture(size, k, 1.0, fonts, |ctx| app.paint_diagram(ctx, pane)))
    }

    /// `f` with document `di` active.
    fn with_diagram_pane<R>(&mut self, di: usize, f: impl FnOnce(&mut App) -> R) -> R {
        let active = self.active;
        self.active = Some(di);
        let r = f(self);
        self.active = active;
        r
    }

    /// The page's and the copied picture's paint of a diagram: apart from its window's (`diagram_ui`).
    fn paint_diagram(&mut self, ctx: &egui::Context, pane: PaneId) {
        egui::CentralPanel::default().frame(egui::Frame::none().fill(Color32::WHITE)).show(ctx, |ui| match pane.kind {
            Pane::Frequency => self.frequency_page(ui, pane),
            Pane::Vector => self.vector_page(ui, pane),
            // The diagram's own characteristics.
            Pane::Circle | Pane::Differential => self.plane_page(ui, pane),
        });
    }
}

fn crop(c: &Canvas, w: usize, h: usize) -> Canvas {
    let mut out = Canvas::white(w.min(c.w), h.min(c.h));
    for y in 0..out.h {
        out.px[y * out.w..(y + 1) * out.w].copy_from_slice(&c.px[y * c.w..y * c.w + out.w]);
    }
    out
}

/// The 1-device-px black frame around R (GDI's Rectangle with the null brush) on a page of `size` px, as shapes
/// in device px: four filled rectangles one pixel thick (a stroked rectangle came out a pixel off the one GDI draws
/// in a test, so the edges are placed as pixels).
fn frame_shapes(r: Rect, size: (usize, usize)) -> Vec<egui::Shape> {
    // Only what lies on the page: an empty or inverted R, or one at its edge, draws nothing out of bounds.
    if size.0 == 0 || size.1 == 0 || r.max.x <= r.min.x || r.max.y <= r.min.y {
        return Vec::new();
    }
    let (x0, y0) = (r.min.x.max(0.0) as usize, r.min.y.max(0.0) as usize);
    let (x1, y1) = ((r.max.x as usize).min(size.0).saturating_sub(1), (r.max.y as usize).min(size.1).saturating_sub(1));
    if x0 > x1 || y0 > y1 {
        return Vec::new();
    }
    let px = |x: usize, y: usize, w: usize, h: usize| egui::Shape::rect_filled(Rect::from_min_size(Pos2::new(x as f32, y as f32), Vec2::new(w as f32, h as f32)), 0.0, Color32::BLACK);
    let (w, h) = (x1 - x0 + 1, y1 - y0 + 1);
    if w <= 2 || h <= 2 {
        // A rectangle two pixels wide or tall: every pixel is on the frame.
        return vec![px(x0, y0, w, h)];
    }
    vec![px(x0, y0, w, 1), px(x0, y1, w, 1), px(x0, y0 + 1, 1, h - 2), px(x1, y0 + 1, 1, h - 2)]
}

/// The resolution a preview of `job` shown `want` px wide is laid out at: the previews' 110 dpi (design §2.6: the header,
/// footer and frame keep their device-pixel places; a smaller sample is the sheet shrunk), or the shown resolution when
/// that is finer, rounded up to 10 dpi so a preview resized in small steps keeps its sheet.
pub fn layout_dpi(job: &Job, want: [usize; 2]) -> f32 {
    let shown = want[0] as f32 / (job.dev.sheet_mm.0 / 25.4).max(1e-3);
    PREVIEW_DPI.max((shown / 10.0).ceil() * 10.0)
}

/// How much to supersample a sheet laid out at `dpi` for a preview shown `want` px wide: about 3 samples across a shown
/// pixel in all (rounded to the nearest whole factor) (layout × supersampling = 3 × the shown resolution), so a layout already finer than the shown size (the
/// 110-dpi floor under a small preview) is not supersampled again (a cold preview costs about what the unsampled one
/// did); 1 to 3.
pub fn sheet_ss(job: &Job, want: [usize; 2], dpi: f32) -> usize {
    let shown = want[0] as f32 / (job.dev.sheet_mm.0 / 25.4).max(1e-3);
    ((3.0 * shown / dpi).round() as usize).clamp(1, 3)
}

/// The supersampling of a sheet of `size` px: 3 × 3 per pixel, less for a big one so the raster stays within 16 Mpx (a
/// 1 × 1 raster is still anti-aliased by the tessellator's feathering).
pub fn smooth_factor(size: [usize; 2]) -> usize {
    let px = (size[0] * size[1]).max(1) as f32;
    ((16.0e6 / px).sqrt().floor() as usize).clamp(1, 3)
}

/// How a laid-out sheet shows at `want` px (w, h): the last step of the previews' one raster path ([`App::preview_canvas`]):
/// the sheet itself when it is that size, else resampled by area-averaging (the sheet is laid out at 110 dpi or finer, so
/// a shown size is a shrink).
pub fn preview_pixels(sheet: &Canvas, want: [usize; 2]) -> Canvas {
    if (sheet.w, sheet.h) == (want[0], want[1]) {
        sheet.clone()
    } else {
        sheet.shrink(want[0], want[1])
    }
}

/// The pure arithmetic of the Windows print paths (#263): the system page setup's (`pagesetup_win`, U8: reading the
/// margin edits, the margins and orientation the dialog is given and returns, the rectangles of its sample) and the
/// print window's (`modernprint`, U7: its page description as a device, the custom page set, the placement on the
/// sheet). Every platform builds it, so it is tested everywhere. Rectangles are `[left, top, right, bottom]` in the
/// sample window's pixels, margins in hundredths of a millimetre (`PSD_INHUNDREDTHSOFMILLIMETERS`), `[left, top, right,
/// bottom]`.
#[cfg_attr(not(windows), allow(dead_code))]
pub mod printmath {
    use super::{Device, PageSetup};
    use crate::vector::Placement;
    use eframe::egui;

    /// DMORIENT_PORTRAIT / DMORIENT_LANDSCAPE: what the `Page Orientation` key already stores (1, 2).
    pub fn dm_orientation(portrait: bool) -> i16 {
        if portrait {
            1
        } else {
            2
        }
    }

    /// The orientation a DEVMODE reports: only landscape (2) is landscape (the store's own rule).
    pub fn portrait_from_dm(orientation: i16) -> bool {
        orientation != 2
    }

    /// A margin edit's text in hundredths of a millimetre: digits with at most one decimal sign, the locale's
    /// (comma or point: either is read), an optional «mm» / «мм» after it. A third decimal rounds the second. `None`
    /// for an empty, negative or otherwise unreadable text.
    pub fn parse_margin_edit(text: &str) -> Option<i32> {
        let lower = text.trim().to_lowercase();
        let t = lower.strip_suffix("mm").or_else(|| lower.strip_suffix("мм" /* not translated: the unit as a user may type it (Russian and Ukrainian spell it alike) */)).unwrap_or(&lower).trim();
        let (int, frac) = match t.find([',', '.']) {
            Some(i) => (&t[..i], &t[i + 1..]),
            None => (t, ""),
        };
        if (int.is_empty() && frac.is_empty()) || !int.chars().chain(frac.chars()).all(|c| c.is_ascii_digit()) {
            return None;
        }
        let whole: i32 = if int.is_empty() { 0 } else { int.parse().ok().filter(|&v| v <= 9999)? };
        let digit = |k: usize| frac.chars().nth(k).map_or(0, |c| c as i32 - '0' as i32);
        let hundredths = digit(0) * 10 + digit(1) + i32::from(digit(2) >= 5);
        Some(whole * 100 + hundredths)
    }

    /// The four margin edits (left, top, right, bottom): all four readable, or `None`.
    pub fn margins_from_edits(texts: [&str; 4]) -> Option<[i32; 4]> {
        let mut m = [0; 4];
        for (v, t) in m.iter_mut().zip(texts) {
            *v = parse_margin_edit(t)?;
        }
        Some(m)
    }

    /// Whether the sample is a landscape sheet: the dialog's own orientation radios (portrait, landscape) when one is
    /// checked, else the full-page rectangle's aspect (wider than tall).
    pub fn is_landscape(full: [i32; 4], radios: (bool, bool)) -> bool {
        match radios {
            (_, true) => true,
            (true, false) => false,
            (false, false) => full[2] - full[0] > full[3] - full[1],
        }
    }

    /// A portrait paper of `mm` turned by the orientation the sample shows.
    pub fn sheet_mm(paper: (f32, f32), landscape: bool) -> (f32, f32) {
        if landscape {
            (paper.1, paper.0)
        } else {
            paper
        }
    }

    /// The margins the sample's rectangles say, for when the edits cannot be read: the margin rectangle's distance
    /// from each side of the full-page rectangle over its size, on a sheet of `sheet` mm. `None` for an empty one.
    pub fn margins_from_rects(full: [i32; 4], margin: [i32; 4], sheet: (f32, f32)) -> Option<[i32; 4]> {
        let (w, h) = ((full[2] - full[0]) as f32, (full[3] - full[1]) as f32);
        if w < 1.0 || h < 1.0 {
            return None;
        }
        let hund = |px: i32, len: f32, mm: f32| ((px.max(0) as f32 / len * mm * 100.0).round()) as i32;
        Some([hund(margin[0] - full[0], w, sheet.0), hund(margin[1] - full[1], h, sheet.1), hund(full[2] - margin[2], w, sheet.0), hund(full[3] - margin[3], h, sheet.1)])
    }

    /// Where the margin rectangle sits in the full-page rectangle for `margins` on a sheet of `sheet` mm (the
    /// inverse of [`margins_from_rects`]): the frame drawn over our picture, whose own picture is the sheet.
    pub fn margin_rect(full: [i32; 4], sheet: (f32, f32), margins: [i32; 4]) -> [i32; 4] {
        let (w, h) = ((full[2] - full[0]) as f32, (full[3] - full[1]) as f32);
        let px = |hmm: i32, len: f32, mm: f32| (hmm as f32 / 100.0 / mm * len).round() as i32;
        [full[0] + px(margins[0], w, sheet.0), full[1] + px(margins[1], h, sheet.1), full[2] - px(margins[2], w, sheet.0), full[3] - px(margins[3], h, sheet.1)]
    }

    /// The page setup after the dialog returned `margins` and a DEVMODE orientation (`None`: none reported), on a
    /// default printer whose portrait paper is `paper` mm: the new margins and orientation, or `old` when the margins
    /// overlap or leave the paper (comdlg32 refuses those itself; this is the same rule behind it).
    pub fn setup_from_result(old: &PageSetup, margins: [i32; 4], orientation: Option<i16>, paper: (f32, f32)) -> PageSetup {
        let portrait = orientation.map_or(old.portrait, portrait_from_dm);
        let new = PageSetup { margins, portrait, ..*old };
        if crate::print_ui::margins_invalid(margins.map(|m| m as f32 / 100.0), new.oriented(paper)) {
            *old
        } else {
            new
        }
    }

    /// The device of a page the print window describes (`PrintTaskOptions::GetPageDescription`, #263 §4.3): the sheet
    /// `sheet_dip` and its imageable rectangle `imageable_dip` in DIPs (1/96 in, the paper and orientation of the
    /// window's ticket), at the ticket's horizontal resolution `dpi_x` (600 when it reports none). The printable area is
    /// the imageable rectangle, placed at its origin on the sheet; the page setup's margins lie inside it (the job's
    /// `setup`, as on a printer's DC). Line widths and the diagram scale follow `dpi_x`; the geometry is in DIPs, so a
    /// different vertical resolution does not matter.
    pub fn ticket_device(sheet_dip: (f32, f32), imageable_dip: egui::Rect, dpi_x: u32) -> Device {
        let dpi = if dpi_x == 0 { 600.0 } else { dpi_x as f32 };
        let px = |dip: f32| (dip / 96.0 * dpi).round().max(0.0) as usize;
        let mm = |dip: f32| dip / 96.0 * 25.4;
        // The imageable rectangle kept on the sheet (a driver's rounding can put it a hair outside).
        let x0 = imageable_dip.min.x.clamp(0.0, sheet_dip.0);
        let y0 = imageable_dip.min.y.clamp(0.0, sheet_dip.1);
        let x1 = imageable_dip.max.x.clamp(x0, sheet_dip.0);
        let y1 = imageable_dip.max.y.clamp(y0, sheet_dip.1);
        Device { w: px(x1 - x0).max(1), h: px(y1 - y0).max(1), dpi, sheet_mm: (mm(sheet_dip.0), mm(sheet_dip.1)), offset: (px(x0), px(y0)) }
    }

    /// The pages a print takes from a job of `count` pages (0-based indices, in order): the 1-based inclusive `ranges`
    /// of the print window's custom page set (Windows passes them but prints every page it is given, U1), each page
    /// once; no ranges: all pages. Pages past the job's end are left out.
    pub fn page_list(ranges: &[(u32, u32)], count: usize) -> Vec<usize> {
        if ranges.is_empty() {
            return (0..count).collect();
        }
        (0..count).filter(|&i| ranges.iter().any(|&(a, b)| (a.min(b) as usize..=a.max(b) as usize).contains(&(i + 1)))).collect()
    }

    /// Why a typed page range is refused (the text the «Зберегти у PDF…» dialog shows).
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum RangeError {
        Empty,
        Syntax,
        Zero,
        Reversed,
        Past(usize),
    }

    impl RangeError {
        pub fn message(self) -> String {
            match self {
                RangeError::Empty => crate::i18n::tr("range-empty"),
                RangeError::Syntax => crate::i18n::tr("range-syntax"),
                RangeError::Zero => crate::i18n::tr("range-zero"),
                RangeError::Reversed => crate::i18n::tr("range-reversed"),
                RangeError::Past(n) => crate::i18n::tr_args("range-past", &[("n", n.into())]),
            }
        }
    }

    /// A page range typed as in the print window («2-3,9-11»): numbers and `a-b` ranges (a not above b) separated by
    /// commas or semicolons, spaces anywhere between the tokens ignored, every page within `1..=count`. The 1-based
    /// inclusive ranges for [`page_list`].
    pub fn parse_page_ranges(text: &str, count: usize) -> Result<Vec<(u32, u32)>, RangeError> {
        if text.trim().is_empty() {
            return Err(RangeError::Empty);
        }
        let number = |t: &str| -> Result<u32, RangeError> {
            let t = t.trim();
            if t.is_empty() || !t.chars().all(|c| c.is_ascii_digit()) {
                return Err(RangeError::Syntax);
            }
            // Too long to be a page number at all: past the end.
            let n: u32 = t.parse().map_err(|_| RangeError::Past(count))?;
            if n == 0 {
                Err(RangeError::Zero)
            } else if n as usize > count {
                Err(RangeError::Past(count))
            } else {
                Ok(n)
            }
        };
        let mut out = Vec::new();
        for token in text.split([',', ';']) {
            let range = match token.split_once('-') {
                Some((a, b)) => (number(a)?, number(b)?),
                None => {
                    let n = number(token)?;
                    (n, n)
                }
            };
            if range.0 > range.1 {
                return Err(RangeError::Reversed);
            }
            out.push(range);
        }
        Ok(out)
    }

    /// Where a scene of `dev` goes on the print control's sheet (`d2d`): device px to DIPs, the printable area at its
    /// offset on the sheet.
    pub fn placement(dev: &Device) -> Placement {
        let k = 96.0 / dev.dpi;
        Placement { offset_dip: (dev.offset.0 as f32 * k, dev.offset.1 as f32 * k), dip_per_px: k }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        /// The print window's page description as a device (#263 §4.3): an imageable rectangle with a non-zero origin
        /// (a printer with hardware margins) is the printable area at its offset; the resolution is the horizontal one,
        /// 600 when none is reported; the sheet's size is the description's.
        #[test]
        fn a_tickets_page_is_a_device_on_its_imageable_area() {
            // A4 landscape as Print to PDF reports it: the whole sheet imageable.
            let a4l = (1122.52, 793.7);
            let whole = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(a4l.0, a4l.1));
            let d = ticket_device(a4l, whole, 600);
            assert_eq!((d.w, d.h, d.offset, d.dpi), (7016, 4961, (0, 0), 600.0));
            assert!((d.sheet_mm.0 - 297.0).abs() < 0.01 && (d.sheet_mm.1 - 210.0).abs() < 0.01, "{:?}", d.sheet_mm);
            // A printer with margins (12.34 x 18.9 DIP at the top left), DpiX 300 (its DpiY may differ: unused).
            let letter = (816.0, 1056.0);
            let im = egui::Rect::from_min_max(egui::pos2(12.34, 18.9), egui::pos2(816.0 - 13.7, 1056.0 - 21.5));
            let d = ticket_device(letter, im, 300);
            assert_eq!(d.offset, (39, 59), "the imageable origin in device px");
            assert_eq!((d.w, d.h), (2469, 3174));
            assert_eq!(d.dpi, 300.0);
            // No resolution: 600.
            assert_eq!(ticket_device(letter, im, 0).dpi, 600.0);
            // An imageable rectangle a hair past the sheet is kept on it; an empty one is one pixel.
            let past = egui::Rect::from_min_max(egui::pos2(-0.2, -0.1), egui::pos2(816.3, 1056.2));
            let d = ticket_device(letter, past, 96);
            assert_eq!((d.w, d.h, d.dpi, d.offset), (816, 1056, 96.0, (0, 0)));
            assert!((d.sheet_mm.0 - 215.9).abs() < 0.01 && (d.sheet_mm.1 - 279.4).abs() < 0.01);
            let empty = egui::Rect::from_min_max(egui::pos2(50.0, 50.0), egui::pos2(50.0, 50.0));
            assert_eq!((ticket_device(letter, empty, 96).w, ticket_device(letter, empty, 96).h), (1, 1));
        }

        /// The custom page set applied by us (U1: Windows prints every page it is given): 1-based inclusive ranges to
        /// 0-based pages in order, each once, none past the job; no ranges: all.
        #[test]
        fn the_custom_page_set_picks_the_pages() {
            assert_eq!(page_list(&[], 4), [0, 1, 2, 3]);
            assert_eq!(page_list(&[(2, 3)], 7), [1, 2]);
            assert_eq!(page_list(&[(5, 6), (1, 1), (2, 2), (6, 9)], 7), [0, 1, 4, 5, 6], "overlaps and order");
            assert_eq!(page_list(&[(9, 12)], 7), Vec::<usize>::new(), "past the end: nothing");
            assert_eq!(page_list(&[(3, 2)], 5), [1, 2], "a reversed range");
            assert_eq!(page_list(&[(1, 3)], 0), Vec::<usize>::new());
        }

        /// The typed page range (the «Зберегти у PDF…» dialog's): ranges and single pages, either separator, spaces
        /// ignored; the empty, malformed, zero, reversed and past-the-end texts refused with their reason.
        #[test]
        fn a_typed_page_range_is_read_or_refused() {
            assert_eq!(parse_page_ranges("2-3,9-11", 12), Ok(vec![(2, 3), (9, 11)]));
            assert_eq!(parse_page_ranges(" 4 ; 1 - 2 ,7", 7), Ok(vec![(4, 4), (1, 2), (7, 7)]));
            assert_eq!(page_list(&parse_page_ranges("5,2-3,3", 6).unwrap(), 6), [1, 2, 4]);
            for (text, why) in [
                ("", RangeError::Empty),
                ("  ", RangeError::Empty),
                ("2-", RangeError::Syntax),
                ("-3", RangeError::Syntax),
                ("1,,3", RangeError::Syntax),
                ("1,", RangeError::Syntax),
                ("a", RangeError::Syntax),
                ("1-2-3", RangeError::Syntax),
                ("+2", RangeError::Syntax),
                ("0", RangeError::Zero),
                ("0-2", RangeError::Zero),
                ("5-3", RangeError::Reversed),
                ("8", RangeError::Past(7)),
                ("2-8", RangeError::Past(7)),
                ("99999999999", RangeError::Past(7)),
            ] {
                assert_eq!(parse_page_ranges(text, 7), Err(why), "{text:?}");
            }
            assert!(RangeError::Past(7).message().contains('7'));
        }

        /// The placement on the print control's sheet: device px to DIPs, the printable area at its offset.
        #[test]
        fn the_placement_puts_the_printable_area_at_its_offset() {
            let im = egui::Rect::from_min_max(egui::pos2(12.34, 18.9), egui::pos2(816.0 - 13.7, 1056.0 - 21.5));
            let dev = ticket_device((816.0, 1056.0), im, 300);
            let p = placement(&dev);
            assert!((p.dip_per_px - 0.32).abs() < 1e-6);
            assert!((p.offset_dip.0 - 12.48).abs() < 1e-4 && (p.offset_dip.1 - 18.88).abs() < 1e-4, "{:?}", p.offset_dip);
            // The printable area's far corner lands inside the sheet in DIPs.
            let far = (p.offset_dip.0 + dev.w as f32 * p.dip_per_px, p.offset_dip.1 + dev.h as f32 * p.dip_per_px);
            assert!(far.0 <= 816.0 && far.1 <= 1056.0, "{far:?}");
            let whole = placement(&Device::sheet(&PageSetup::default(), 600.0));
            assert_eq!((whole.offset_dip, whole.dip_per_px), ((0.0, 0.0), 0.16));
        }

        #[test]
        fn a_margin_edit_reads_with_either_decimal_sign() {
            for (text, hund) in [("20", 2000), ("20,00", 2000), (" 12,5 ", 1250), ("12.34", 1234), ("0,07", 7), (",5", 50), ("5.", 500), ("12,345", 1235), ("12,344", 1234), ("7,5 mm", 750), ("7,5мм", 750), ("0", 0)] {
                assert_eq!(parse_margin_edit(text), Some(hund), "{text:?}");
            }
            for bad in ["", "  ", "-3", "1,2,3", "1.2.3", "abc", "12 3", "1e3", "99999", ",", "mm"] {
                assert_eq!(parse_margin_edit(bad), None, "{bad:?}");
            }
        }

        #[test]
        fn the_four_edits_are_all_or_nothing() {
            assert_eq!(margins_from_edits(["12,5", "7", "3,25", "0"]), Some([1250, 700, 325, 0]));
            assert_eq!(margins_from_edits(["12,5", "", "3,25", "0"]), None);
        }

        #[test]
        fn margins_and_orientation_round_trip_through_the_dialog() {
            let old = PageSetup { margins: [1234, 2345, 987, 1111], portrait: true, at_100: false };
            let a4 = (210.0, 297.0);
            for portrait in [true, false] {
                let given = PageSetup { portrait, ..old };
                let back = setup_from_result(&old, given.margins, Some(dm_orientation(given.portrait)), a4);
                assert_eq!(back, given, "portrait {portrait}");
            }
            // The key's own value (1 / 2) is the DEVMODE's.
            let mut v = std::collections::HashMap::new();
            PageSetup { portrait: false, ..old }.store(&mut v);
            assert_eq!(v["Print Parameters/Page Orientation"], dm_orientation(false).to_string());
            // No orientation reported: the old one stays.
            assert!(!setup_from_result(&PageSetup { portrait: false, ..old }, old.margins, None, a4).portrait);
            // An orientation other than landscape is portrait.
            assert!(portrait_from_dm(0) && portrait_from_dm(1) && !portrait_from_dm(2));
        }

        #[test]
        fn margins_that_leave_the_paper_keep_the_old_ones() {
            let old = PageSetup { margins: [1234, 2345, 987, 1111], portrait: true, at_100: false };
            let a4 = (210.0, 297.0);
            // Landscape turns the paper: 297 wide, 210 tall.
            let ok = setup_from_result(&old, [14000, 1000, 14000, 1000], Some(2), a4);
            assert_eq!((ok.margins, ok.portrait), ([14000, 1000, 14000, 1000], false));
            let bad = setup_from_result(&old, [14000, 10000, 14000, 11100], Some(2), a4);
            assert_eq!(bad, old, "top + bottom exceed the 210 mm side");
            assert_eq!(setup_from_result(&old, [10600, 0, 10500, 0], Some(1), a4), old, "left + right exceed 210 mm");
        }

        #[test]
        fn the_samples_rectangles_and_the_margins_agree() {
            // A portrait A4 sample, 91 x 130 px at (134, 13).
            let full = [134, 13, 225, 143];
            let sheet = sheet_mm((210.0, 297.0), is_landscape(full, (true, false)));
            assert_eq!(sheet, (210.0, 297.0));
            let margins = [2000, 2000, 2000, 2000];
            let r = margin_rect(full, sheet, margins);
            assert_eq!(r, [134 + 9, 13 + 9, 225 - 9, 143 - 9]);
            let back = margins_from_rects(full, r, sheet).unwrap();
            // A pixel is 2.3 mm wide here: the rectangle can say the margins to a pixel only.
            for (b, m) in back.iter().zip(margins) {
                assert!((b - m).abs() <= 250, "{back:?}");
            }
            // Landscape: the sheet is turned and so is the sample.
            let wide = [100, 20, 230, 111];
            assert!(is_landscape(wide, (false, false)) && !is_landscape(full, (false, false)));
            // A square sheet follows the dialog's radios, not the aspect.
            let square = [0, 0, 100, 100];
            assert!(is_landscape(square, (false, true)) && !is_landscape(square, (true, false)) && !is_landscape(square, (false, false)));
            assert!(!is_landscape(wide, (true, false)), "the radio rules over the aspect");
            assert_eq!(sheet_mm((210.0, 297.0), true), (297.0, 210.0));
            // A full rectangle with no size gives no margins.
            assert_eq!(margins_from_rects([5, 5, 5, 50], [5, 5, 5, 50], (210.0, 297.0)), None);
            // Zero margins sit on the rectangle.
            assert_eq!(margin_rect(full, sheet, [0; 4]), full);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::Command;
    use crate::testkit::demo_app;

    /// The miniature is exactly the wanted size, also when the sample is larger than the 110-dpi sheet (a small paper),
    /// and carries the page's ink.
    #[test]
    fn the_miniature_is_always_the_wanted_size() {
        let mut app = demo_app();
        let serial = app.docs[0].serial;
        let setup = PageSetup { margins: [1234, 987, 1111, 1500], portrait: true, at_100: false };
        let a4 = crate::spool::Paper::whole("A4", A4_MM);
        let label = crate::spool::Paper::whole("Label", (25.0, 60.0));
        for (paper, want) in [(&a4, [91usize, 130]), (&a4, [300, 400]), (&a4, [1, 1]), (&label, [120, 280]), (&label, [10, 24])] {
            let c = app.miniature(serial, setup, paper, want).expect("the document is there");
            assert_eq!((c.w, c.h, c.px.len()), (want[0], want[1], want[0] * want[1]), "{} {want:?}", paper.name);
        }
        let c = app.miniature(serial, setup, &a4, [182, 260]).unwrap();
        assert!(c.px.iter().any(|p| *p != [255, 255, 255]), "ink on the sheet");
        assert!(app.miniature(serial + 1, setup, &a4, [91, 130]).is_none(), "a document that is gone");
    }

    /// The three previews are one raster path (#334): each place lays its sheet out through `App::preview_sheet` (counted
    /// per thread: a place that drew its own raster would not count), and the same page at the same size is the same
    /// pixels (the miniature's and ours drawn as a preview, the window's as it prints: the footer's link is underlined
    /// only there). The preview is anti-aliased: the curves' edges have in-between greys.
    #[test]
    fn the_three_previews_take_the_one_path() {
        let mut app = demo_app();
        app.docs[0].print_ticks = [true, false, false, false, false];
        let serial = app.docs[0].serial;
        let setup = PageSetup { margins: [1234, 987, 1111, 1500], portrait: true, at_100: false };
        let a4 = crate::spool::Paper::whole("A4", A4_MM);
        let want = [301usize, 427];
        let count = || PREVIEW_SHEETS.with(std::cell::Cell::get);
        let before = count();
        let mini = app.miniature(serial, setup, &a4, want).unwrap();
        assert_eq!(count(), before + 1, "the page-setup sample's sheet");
        let dev = Device::printable(setup.oriented(a4.mm), setup.oriented_margins(a4.margins), MINIATURE_DPI);
        let job = app.print_job(0, dev, setup);
        let fonts = app.print.fonts.clone();
        let ours = app.preview_canvas(&fonts, &job, 0, true, want);
        let window = app.window_preview(serial, &job, 0, want);
        assert_eq!(count(), before + 3, "ours and the print window's page");
        let as_printed = app.preview_canvas(&fonts, &job, 0, false, want);
        assert_eq!((mini.px == ours.px, window.px == as_printed.px), (true, true), "one path: the same pixels");
        let greys = ours.px.iter().filter(|p| p[0] == p[1] && p[1] == p[2] && p[0] > 40 && p[0] < 215).count();
        let colours = ours.px.iter().collect::<std::collections::HashSet<_>>().len();
        assert!(colours > 200 && greys > 200, "anti-aliased: {colours} colours, {greys} greys");
        // The layout floor of design §2.6: a small sample is the 110-dpi sheet shrunk, a big one is laid out finer.
        assert_eq!((layout_dpi(&job, [91, 130]), layout_dpi(&job, [499, 353])), (110.0, 110.0));
        assert!(layout_dpi(&job, [1700, 2400]) > 110.0);
        // The work is bounded by the shown size: layout × supersampling is at most 3 shown pixels' worth of samples
        // across (plus one layout step), and nothing at all above the layout when the layout is already 3 × finer.
        for w in [91usize, 137, 301, 499, 720, 1170, 1755] {
            let want = [w, w * 14 / 10];
            let (dpi, shown) = (layout_dpi(&job, want), w as f32 / (job.dev.sheet_mm.0 / 25.4));
            let ss = sheet_ss(&job, want, dpi);
            assert!(dpi * ss as f32 <= (3.0 * shown).max(dpi) + dpi, "w {w}: layout {dpi} x {ss} for {shown} shown");
            assert!((1..=3).contains(&ss), "w {w}");
        }
        assert_eq!((sheet_ss(&job, [91, 130], 110.0), sheet_ss(&job, [301, 427], 110.0), sheet_ss(&job, [360, 510], 110.0), sheet_ss(&job, [499, 353], 110.0)), (1, 1, 1, 2), "a small preview is not supersampled again");
    }

    /// Thin lines keep their ink in the preview's raster (#334): 1-pt lines at non-round spacing at 0.3, 0.5 and 0.7 px a
    /// point, drawn at the layout (the scale is the layout's pixel a point) and averaged, each carry about a pixel's worth
    /// of ink, whatever the sampling (a pen of 0.3 px would carry 0.3 without the minimum pen), and 11-pt text keeps its
    /// ink.
    #[test]
    fn thin_lines_keep_their_ink_in_the_smooth_raster() {
        let fonts = egui::FontDefinitions::default();
        let drawn = |k: f32, lines: bool| -> Canvas {
            let size = Vec2::new(300.0, 300.0);
            let layer = raster::capture(size, k, 1.0, &fonts, |ctx| {
                let p = ctx.layer_painter(egui::LayerId::background());
                if lines {
                    for i in 0..12 {
                        p.hline(0.0..=300.0, 7.3 + 23.17 * i as f32, Stroke::new(1.0f32, Color32::BLACK));
                    }
                } else {
                    p.text(Pos2::new(5.0, 40.3), Align2::LEFT_TOP, "ГЖЩ Hxg", FontId::proportional(11.0), Color32::BLACK);
                }
            });
            let n = (300.0 * k).round() as usize;
            let mut scene = Scene::white(n, n, 96.0);
            scene.layers.push(layer);
            scene.rasterise_smooth(3)
        };
        for k in [0.3f32, 0.5, 0.7] {
            let c = drawn(k, true);
            let col = c.w / 2;
            for i in 0..12 {
                let y = (7.3 + 23.17 * i as f32) * k;
                let (y0, y1) = ((y as usize).saturating_sub(2), (y as usize + 3).min(c.h));
                let ink: f32 = (y0..y1).map(|yy| (255.0 - c.get(col, yy)[0] as f32) / 255.0).sum();
                assert!(ink >= 0.8, "k = {k}: line {i} carries {ink} of a pixel's ink");
            }
            // Text keeps its ink: the total, in pixel areas, is the text at a pixel a point's scaled by the area.
            let ink = |c: &Canvas| c.px.iter().map(|p| (255.0 - p[0] as f32) / 255.0).sum::<f32>();
            let (shown, full) = (ink(&drawn(k, false)), ink(&drawn(1.0, false)) * k * k);
            assert!(shown >= 0.7 * full && shown <= 2.0 * full, "k = {k}: {shown} px of text ink against {full}");
        }
    }

    /// The print window's job, preview page and print page (#263 §4.3): the job is the document found by serial, on
    /// the window's page (its orientation the sheet's), with the toggles' ticks, not the document's; the preview page is
    /// exactly the window's pixels at 100 % and 150 % (a size above the 110-dpi sheet laid out at the wanted resolution,
    /// not enlarged), carries the page's ink, and is a white sheet for a page the job lacks or a document that is gone;
    /// the print page is the vector scene, one white sheet with nothing ticked.
    #[test]
    fn the_print_windows_job_preview_and_page() {
        let mut app = demo_app();
        let serial = app.docs[0].serial;
        app.docs[0].print_ticks = [false; 5];
        // A4 landscape as Print to PDF describes it, 600 dpi.
        let whole = Rect::from_min_size(Pos2::ZERO, Vec2::new(1122.52, 793.7));
        let dev = printmath::ticket_device((1122.52, 793.7), whole, 600);
        let margins = [1234, 987, 1111, 1500];
        let job = app.window_job(serial, dev, margins, false, [true, true, false, false, false]).expect("the document is there");
        assert_eq!((job.setup.margins, job.setup.portrait, job.attrib_dpi), (margins, false, 600.0));
        assert_eq!(job.pages.last(), Some(&PageKind::Diagram(PaneId::FREQUENCY)), "the toggles' ticks, not the document's");
        assert!(app.window_job(serial + 1, dev, margins, false, [true; 5]).is_none(), "a document that is gone");
        // The window's preview page: 499 x 353 DIPs at 100 % and at 150 %; a page wider than the 110-dpi sheet.
        for want in [[499usize, 353], [749, 529], [1600, 1131]] {
            let c = app.window_preview(serial, &job, 0, want);
            assert_eq!((c.w, c.h, c.px.len()), (want[0], want[1], want[0] * want[1]), "{want:?}");
            assert!(c.px.iter().any(|p| *p != [255, 255, 255]), "{want:?}: the page's ink");
        }
        let white = |c: &Canvas| c.px.iter().all(|p| *p == [255, 255, 255]);
        assert!(white(&app.window_preview(serial, &job, job.pages.len(), [100, 70])), "no such page: a white sheet");
        assert!(white(&app.window_preview(serial + 1, &job, 0, [100, 70])), "the document gone: a white sheet");
        // The print control's page: the vector scene (shapes only), one white sheet when nothing is ticked.
        let scene = app.window_scene(serial, &job, 0).unwrap();
        assert!(scene.layers.iter().all(|l| l.raster.is_none()) && !scene.layers.is_empty());
        let none = app.window_job(serial, dev, margins, false, [false; 5]).unwrap();
        let blank = app.window_scene(serial, &none, 0).unwrap();
        assert!(blank.layers.is_empty() && blank.size == (dev.w, dev.h));
        assert!(app.window_scene(serial + 1, &job, 0).is_none());
    }

    #[test]
    fn page_count_packs_whole_lanes_and_keeps_the_band() {
        // P = 300, band 30: 93 + 93 + 93 = 279 ≥ 270 → the third lane opens page 2.
        assert_eq!(osc_page_count(&[93.0, 93.0, 93.0], 30.0, 300.0), 2);
        assert_eq!(osc_page_count(&[93.0, 93.0], 30.0, 300.0), 1);
        assert_eq!(osc_page_count(&[], 75.0, 300.0), 1);
        let p = paged_tops(&[93.0, 93.0, 93.0, 20.0], 30.0, 300.0);
        assert_eq!(p.tops, [0.0, 93.0, 299.0, 392.0], "the third lane moves to the next page top − 1");
        assert_eq!(p.ruler_before, [None, None, Some(300.0), None]);
        assert_eq!(p.bg_tops, [0.0, 93.0, 186.0, 392.0], "its background stays behind; the next one is in step");
    }

    #[test]
    fn queue_order_and_setup_persistence() {
        assert_eq!(page_queue([true, true, false, true, true], 2, &[]), [PageKind::Osc(0), PageKind::Osc(1), PageKind::Diagram(PaneId::FREQUENCY), PageKind::Diagram(PaneId::CIRCLE), PageKind::Diagram(PaneId::DIFFERENTIAL)]);
        assert!(page_queue([false; 5], 3, &[]).is_empty());
        let mut v = std::collections::HashMap::new();
        let s = PageSetup { margins: [1000, 1500, 2000, 2500], portrait: false, at_100: false };
        s.store(&mut v);
        assert_eq!(v["Print Parameters/Page Orientation"], "2");
        assert_eq!(PageSetup::load(&v), s);
        assert_eq!(PageSetup::load(&Default::default()), PageSetup::default());
        // A4 at 96 dpi with 20 mm margins: R = (76, 76) .. (718, 1047).
        let dev = Device::sheet(&PageSetup::default(), 96.0);
        assert_eq!((dev.w, dev.h), (794, 1123));
        assert_eq!(dev.margin_rect(&PageSetup::default()), Rect::from_min_max(Pos2::new(76.0, 76.0), Pos2::new(718.0, 1047.0)));
    }

    /// Nothing is printed along the top edge of a plane's sheet: a strip of its window's old splitter was, at print scale 1.
    #[test]
    fn the_top_edge_of_a_planes_page_is_white() {
        use crate::app::PaneId;
        let mut app = demo_app();
        app.docs[0].print_ticks = [true; 5];
        for p in [PaneId::CIRCLE, PaneId::DIFFERENTIAL] {
            app.geo.pane_canvas.push((p, Rect::from_min_size(Pos2::ZERO, Vec2::new(400.0, 300.0))));
        }
        let fonts = egui::FontDefinitions::default();
        for dpi in [110.0, 150.0, 300.0] {
            let setup = PageSetup::default();
            let job = app.print_job(0, Device::sheet(&setup, dpi), setup);
            for p in [PaneId::CIRCLE, PaneId::DIFFERENTIAL] {
                let page = job.pages.iter().position(|q| *q == PageKind::Diagram(p)).expect("its page");
                let c = app.render_page(&fonts, &job, page, false);
                assert!(c.px[..5 * c.w].iter().all(|q| *q == [255; 3]), "{p:?} at {dpi} dpi");
            }
        }
    }

    /// The Demo record's first channel alone on the frequency page, its harmonics tiny but not zero (1e-9 of
    /// the fundamental's 123: bars with no height, none exactly 0), rendered at `dpi`; the canvas and the
    /// channel's colour and the scale.
    fn tiny_harmonics_page(dpi: f32) -> (Canvas, [u8; 3], usize) {
        tiny_harmonics_page_in(dpi, None)
    }

    /// The same, with the live frequency pane `pane` px (w, h) wide: a real print tiles the panels by its aspect,
    /// which makes the plot narrower than tall (`f` < 1) and rounds a flat bar to a box one row tall.
    fn tiny_harmonics_page_in(dpi: f32, pane: Option<(f32, f32)>) -> (Canvas, [u8; 3], usize) {
        let mut app = App::new();
        if let Some((w, h)) = pane {
            app.geo.pane_canvas.push((crate::app::PaneId::FREQUENCY, egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(w, h))));
        }
        app.dispatch(Command::Demo);
        {
            let d = &mut app.docs[0];
            let n = d.osc.samples_per_cycle().max(2);
            let len = d.osc.analog[0].samples.len();
            d.osc.analog[0].samples = (0..len).map(|i| { let a = std::f64::consts::TAU * i as f64 / n as f64; 123.0 * a.sin() + 1e-6 * (3.0 * a).sin() + 2e-6 * (5.0 * a).cos() }).collect();
            d.recompute(false);
            for c in &mut d.chans {
                c.on_freq = false;
            }
            d.chans[0].on_freq = true;
            d.main_cursor = len - 1;
        }
        let colour = app.docs[0].chans[0].color;
        app.docs[0].print_ticks = [false, true, false, false, false];
        let setup = PageSetup::default();
        let job = app.print_job(0, Device::sheet(&setup, dpi), setup);
        let c = app.render_page(&egui::FontDefinitions::default(), &job, 0, false);
        (c, [colour.r(), colour.g(), colour.b()], diagram_scale(job.attrib_dpi) as usize)
    }

    /// #158: a frequency bar with no height (a bin of 1e-8 of the largest, above the rounding of #695) prints as one line of
    /// the pen's width centred on its edge (as GDI's `Rectangle` draws it), not as the
    /// outline's edges inside the box (all of it above the baseline).
    #[test]
    fn a_frequency_bar_with_no_height_prints_one_pen_wide_line() {
        let (c, want, s) = tiny_harmonics_page(600.0);
        assert_eq!(s, 6);
        // The longest vertical run of the channel's own colour in each column.
        let mut runs = vec![0usize; c.w];
        for (x, run) in runs.iter_mut().enumerate() {
            let mut cur = 0;
            for y in 0..c.h {
                cur = if c.get(x, y) == want { cur + 1 } else { 0 };
                *run = (*run).max(cur);
            }
        }
        // The tall bar's columns (its sides are runs of many rows) are left out.
        let tall: Vec<usize> = (0..c.w).filter(|&x| runs[x] > 4 * s).collect();
        let (lo, hi) = (*tall.first().expect("the fundamental's bar"), *tall.last().unwrap());
        let thin: Vec<usize> = (0..c.w).filter(|&x| x < lo || x > hi).map(|x| runs[x]).filter(|&r| r > 0).collect();
        assert!(!thin.is_empty(), "the flat bars are drawn");
        // The pen is `s` wide, centred on the bar's edge, and the baseline (`s / 2` wide) covers its middle (GDI
        // at 600 dpi: two rows of colour above the baseline, three of baseline, one below, #238;
        // with this test's page offset, one above and two below: never more than `s / 2` in one run).
        assert!(thin.iter().all(|&r| r <= s / 2), "a flat bar is the pen's width centred on its edge, the baseline over its middle: {:?}", thin.iter().max());
    }

    /// #238: on a real print the frequency page tiles by the live pane's aspect, and a bar with no height
    /// then comes out one row tall. GDI's `Rectangle` strokes the path from `top` to `bottom - 1`, so that box is
    /// the same flat line, centred on its top row: the pen's `s` rows, the baseline over the middle (GDI at 600 dpi:
    /// two rows of colour above the baseline, three of baseline, one below; an earlier version drew the outline of
    /// the box, twelve rows). Every non-background row counts, not only the exact colour.
    #[test]
    fn a_frequency_bar_one_row_tall_prints_the_same_pen_wide_line() {
        let (c, want, s) = tiny_harmonics_page_in(600.0, Some((568.0, 130.0)));
        assert_eq!(s, 6);
        let bg = [255u8, 255, 255];
        // A flat bar's column: the channel's colour in it, but not a tall bar's side (many rows).
        let mut checked = 0;
        for x in 0..c.w {
            let colour_rows = (0..c.h).filter(|&y| c.get(x, y) == want).count();
            // The flat bars' columns carry the pen's colour rows next to the baseline; a column with none, or with a tall
            // bar's side or top edge, is not one.
            if colour_rows == 0 || colour_rows > 2 * s || (0..c.h).filter(|&y| c.get(x, y) == want).any(|y| c.get(x, y + 1) != want && c.get(x, y + 1) != [50, 50, 50] && c.get(x, y.saturating_sub(1)) != want && c.get(x, y.saturating_sub(1)) != [50, 50, 50]) {
                continue;
            }
            // The stack around the baseline: first and last non-background row of the colour's neighbourhood.
            let ys: Vec<usize> = (0..c.h).filter(|&y| c.get(x, y) == want).collect();
            let (lo, hi) = (*ys.first().unwrap(), *ys.last().unwrap());
            if hi - lo > 2 * s || c.get(x, lo.saturating_sub(40)) != bg && c.get(x, hi + 40) != bg {
                continue;
            }
            // Every non-background row within 1.5 s of the baseline (the colour's own rows, a feathered edge, anything; the axis
            // label's text starts 2 s under it): the pen's s.
            let base: Vec<usize> = (lo..=hi).filter(|&y| c.get(x, y) != want).collect();
            let (b0, b1) = (base[0], base[base.len() - 1]);
            let ink: Vec<usize> = (b0.saturating_sub(3 * s / 2)..=(b1 + 3 * s / 2).min(c.h - 1)).filter(|&y| c.get(x, y) != bg).collect();
            assert_eq!((ink.first().copied(), ink.last().copied()), (Some(lo), Some(hi)), "no other ink beside the pen, column {x}");
            let rows: Vec<usize> = (lo..=hi).collect();
            assert_eq!(ink.len(), s, "every non-background row is one of the pen's {s}, column {x}");
            assert_eq!(rows.len(), s, "a flat bar's colour and baseline cover the pen's {s} rows, column {x}: {lo}..{hi}");
            // The baseline (s / 2 rows) sits in the pen's middle: two rows of colour above it, one below.
            assert_eq!((base[0] - lo, hi - base[base.len() - 1]), (2, 1), "colour above and below the baseline, column {x}");
            checked += 1;
        }
        assert!(checked > 10, "the flat bars were found: {checked}");
    }

    /// #158 on the screen (s = 1: a printer under 192 dpi, the 1-pixel pen): a bar with no height draws
    /// nothing; the channel's colour is only in the tall bar and the legend's swatch.
    #[test]
    fn a_frequency_bar_with_no_height_draws_nothing_at_scale_one() {
        let (c, want, s) = tiny_harmonics_page(150.0);
        assert_eq!(s, 1);
        let blobs = colour_blobs(&c, want);
        // The fundamental's bar is the tall blob; whatever else carries the colour is the legend's swatch, one
        // small box. A flat bar's tick would be a blob of its own beside the bar, far from the swatch.
        let tall = *blobs.iter().max_by_key(|b| b.3 - b.1).expect("the fundamental's bar");
        assert!(tall.3 - tall.1 > 100, "the fundamental's bar is tall: {tall:?}");
        let rest: Vec<_> = blobs.iter().filter(|&&b| b != tall).collect();
        let (x0, y0) = (rest.iter().map(|b| b.0).min().unwrap_or(0), rest.iter().map(|b| b.1).min().unwrap_or(0));
        let (x1, y1) = (rest.iter().map(|b| b.2).max().unwrap_or(0), rest.iter().map(|b| b.3).max().unwrap_or(0));
        assert!(!rest.is_empty() && x1 - x0 <= 12 && y1 - y0 <= 12, "the channel's colour outside the tall bar is the swatch alone: {blobs:?}");
    }

    /// The channel's colour in 8-connected blobs, as bounding boxes (x0, y0, x1, y1).
    fn colour_blobs(c: &Canvas, want: [u8; 3]) -> Vec<(usize, usize, usize, usize)> {
        let mut seen = vec![false; c.w * c.h];
        let mut blobs = Vec::new();
        for y0 in 0..c.h {
            for x0 in 0..c.w {
                if seen[y0 * c.w + x0] || c.get(x0, y0) != want {
                    continue;
                }
                let (mut bb, mut stack) = ((x0, y0, x0, y0), vec![(x0, y0)]);
                seen[y0 * c.w + x0] = true;
                while let Some((x, y)) = stack.pop() {
                    bb = (bb.0.min(x), bb.1.min(y), bb.2.max(x), bb.3.max(y));
                    for (nx, ny) in (y.saturating_sub(1)..=(y + 1).min(c.h - 1)).flat_map(|ny| (x.saturating_sub(1)..=(x + 1).min(c.w - 1)).map(move |nx| (nx, ny))) {
                        if !seen[ny * c.w + nx] && c.get(nx, ny) == want {
                            seen[ny * c.w + nx] = true;
                            stack.push((nx, ny));
                        }
                    }
                }
                blobs.push(bb);
            }
        }
        blobs
    }

    /// #191: on a real print a vector legend that does not fit starts at the page's `6·s`, left of R
    /// (the painter gets R in page coordinates); in the preview, whose bitmap starts at R, and
    /// when it fits (centred in R) the start is R's.
    #[test]
    fn the_vector_legend_that_does_not_fit_starts_at_the_pages_origin_in_a_print() {
        let mut app = demo_app();
        {
            let d = &mut app.docs[0];
            for (i, c) in d.osc.analog.iter_mut().enumerate() {
                c.id = format!("Channel number {i} of a long feeder name that cannot fit a page");
            }
            for c in &mut d.chans {
                c.on_vector = true;
            }
        }
        app.insts[PaneId::VECTOR].opts.vec_show_values = false;
        let colour = app.docs[0].chans[0].color;
        app.docs[0].print_ticks = [false, false, true, false, false];
        let setup = PageSetup::default();
        let dev = Device::sheet(&setup, 300.0);
        let job = app.print_job(0, dev, setup);
        let s = diagram_scale(job.attrib_dpi) as usize;
        let r = dev.margin_rect(&setup);
        let fonts = egui::FontDefinitions::default();
        // The first swatch's column: the leftmost pixel of the first channel's colour in the legend's rows
        // (below the circle, above the footer).
        let first = |c: &Canvas, preview: bool| {
            let want = [colour.r(), colour.g(), colour.b()];
            let rows = (r.max.y as usize - 40 * s)..(r.max.y as usize);
            let from = if preview { r.min.x as usize } else { 0 };
            let at = (from..c.w).find(|&x| rows.clone().any(|y| c.get(x, y) == want));
            at.expect("the legend's first swatch")
        };
        let real = app.render_page(&fonts, &job, 0, false);
        let x = first(&real, false);
        assert!(x < r.min.x as usize && (x as i64 - 6 * s as i64).abs() <= 2, "a print starts at the page's 6·s = {}: {x} (R at {})", 6 * s, r.min.x);
        let preview = app.render_page(&fonts, &job, 0, true);
        let x = first(&preview, true);
        assert!((x as i64 - (r.min.x as i64 + 6 * s as i64)).abs() <= 2, "the preview starts at R + 6·s: {x}");
    }

    /// #191: the vector page's painter sets no clip, so on a real print the legend that does not fit
    /// runs past R onto the sheet; the preview's bitmap is R, which cuts it. The table's start, when it does not
    /// fit, is R's left + m on paper too (the painter adds the rect's left).
    #[test]
    fn nothing_clips_the_vector_page_to_r_on_a_real_print() {
        let mut app = demo_app();
        {
            let d = &mut app.docs[0];
            for (i, c) in d.osc.analog.iter_mut().enumerate() {
                c.id = format!("Channel number {i} of a long feeder name that cannot fit a page");
            }
            for c in &mut d.chans {
                c.on_vector = true;
            }
        }
        app.insts[PaneId::VECTOR].opts.vec_show_values = false;
        app.docs[0].print_ticks = [false, false, true, false, false];
        let setup = PageSetup::default();
        let dev = Device::sheet(&setup, 300.0);
        let job = app.print_job(0, dev, setup);
        let s = diagram_scale(job.attrib_dpi) as usize;
        let r = dev.margin_rect(&setup);
        let fonts = egui::FontDefinitions::default();
        // The legend's rows: just under the circle, above the footer; right of R's right edge.
        let past = |c: &Canvas| {
            let (x0, y0, y1) = (r.max.x as usize + 2, r.max.y as usize - 40 * s, r.max.y as usize);
            (y0..y1).flat_map(|y| (x0..c.w).map(move |x| (x, y))).filter(|&(x, y)| c.get(x, y) != [255, 255, 255]).count()
        };
        assert!(past(&app.render_page(&fonts, &job, 0, false)) > 0, "a real print lets the legend run onto the sheet");
        assert_eq!(past(&app.render_page(&fonts, &job, 0, true)), 0, "the preview's bitmap is R");
        // The table (values shown), wider than R: its left border is R's left + 6s.
        app.insts[PaneId::VECTOR].opts.vec_show_values = true;
        let real = app.render_page(&fonts, &job, 0, false);
        let rows = (r.min.y as usize + 20 * s)..(r.max.y as usize - 4 * s);
        let leftmost = (0..real.w).find(|&x| rows.clone().filter(|&y| real.get(x, y) != [255, 255, 255]).count() > 8 * s);
        let x = leftmost.expect("the table's first vertical line");
        assert!((x as i64 - (r.min.x as i64 + 6 * s as i64)).abs() <= s as i64, "the table starts at R + 6s: {x} (R at {})", r.min.x);
    }

    /// The printed header is the screen's (design §3.7): the rows with Roboto Mono, the toggles as plain labels only
    /// while on, no selection fill, no button faces; the page renders headless to a PDF too.
    /// `FV_LANES_PRINT_IMG=<file.ppm>` also saves the page as a picture.
    #[test]
    fn the_printed_header_is_the_screens_without_buttons_or_selection() {
        crate::dpi::set(96);
        let mut app = demo_app();
        app.docs[0].chans[0].invert = true;
        app.docs[0].chans[0].name_color = Some(Color32::from_rgb(9, 8, 7));
        // Names in several formats (#453): the picture shows them on paper.
        app.docs[0].chans[1].name_style = crate::app::NameStyle { bold: true, italic: false, underline: true };
        app.docs[0].chans[2].name_style = crate::app::NameStyle { bold: false, italic: true, underline: false };
        app.docs[0].chans[3].name_style = crate::app::NameStyle { bold: true, italic: true, underline: true };
        app.docs[0].selection = [crate::app::ChanKey::Analog(0), crate::app::ChanKey::Digital(0)].into_iter().collect();
        let setup = PageSetup::default();
        let dev = Device::sheet(&setup, 96.0);
        let job = app.print_job(0, dev, setup);
        let ctx = egui::Context::default();
        ctx.set_fonts(crate::app_fonts());
        let out = ctx.run(egui::RawInput::default(), |ctx| app.paint_osc_slice(ctx, 0, &job.plan, 0, 0.0));
        let text = |s: &egui::epaint::ClippedShape| match &s.shape {
            egui::Shape::Text(t) => Some((t.galley.text().to_string(), t.galley.job.sections.first().map(|f| f.format.color))),
            _ => None,
        };
        let texts: Vec<(String, Option<Color32>)> = out.shapes.iter().filter_map(text).collect();
        assert!(texts.iter().any(|(t, _)| t == "RMS:") && texts.iter().any(|(t, _)| t == "H1:"), "the header's stat rows");
        assert!(texts.iter().any(|(_, c)| *c == Some(Color32::from_rgb(9, 8, 7))), "the name in its name colour");
        assert!(texts.iter().any(|(t, _)| t == "-1"), "an on toggle is printed as a plain label");
        assert!(!texts.iter().any(|(t, _)| t == "-DC" || t == "RMS"), "an off toggle is not printed");
        let fills = out.shapes.iter().filter(|s| matches!(&s.shape, egui::Shape::Rect(r) if r.fill == crate::theme::CHECKED || r.fill == crate::theme::SUNKEN)).count();
        assert_eq!(fills, 0, "no selection fill and no button face on paper");
        let faces = out.shapes.iter().filter(|s| matches!(&s.shape, egui::Shape::Rect(r) if r.rect.size() == Vec2::splat(23.0) || r.rect.size() == Vec2::splat(24.0))).count();
        assert_eq!(faces, 0, "no toggle boxes");
        // The page goes through the PDF writer and the raster.
        let fonts = crate::app_fonts();
        let pdf = app.job_pdf(&fonts, &job).expect("a PDF");
        assert!(pdf.starts_with(b"%PDF") && pdf.len() > 2000);
        if let Ok(path) = std::env::var("FV_LANES_PRINT_IMG") {
            let c = app.render_page(&fonts, &job, 0, false);
            let mut ppm = format!("P6
{} {}
255
", c.w, c.h).into_bytes();
            ppm.extend(c.px.iter().flatten());
            std::fs::write(path, ppm).unwrap();
        }
    }

    /// #409: a discrete channel's bar is printed in the colour the curve-colour command gave it, else grey (#630).
    #[test]
    fn a_discrete_bar_is_printed_in_its_curve_colour() {
        crate::dpi::set(96);
        let mut app = demo_app();
        let blue = Color32::from_rgb(10, 60, 200);
        app.docs[0].selection = [crate::app::ChanKey::Digital(0)].into_iter().collect();
        app.docs[0].set_color_selected(blue);
        app.docs[0].selection.clear();
        // The page starts just before the channel's first transition, so a bar is on it.
        let at = (1..app.docs[0].osc.sample_count()).find(|&k| app.docs[0].dig_on(0, k) != app.docs[0].dig_on(0, k - 1)).unwrap_or(2);
        app.docs[0].first = at.saturating_sub(2);
        let setup = PageSetup::default();
        let dev = Device::sheet(&setup, 96.0);
        let job = app.print_job(0, dev, setup);
        let ctx = egui::Context::default();
        ctx.set_fonts(crate::app_fonts());
        let out = ctx.run(egui::RawInput::default(), |ctx| app.paint_osc_slice(ctx, 0, &job.plan, 0, 0.0));
        let bars = |out: &egui::FullOutput, col: Color32| out.shapes.iter().filter(|s| matches!(&s.shape, egui::Shape::Rect(r) if r.fill == col)).count();
        assert!(bars(&out, blue) > 0, "the bar is printed in its colour");
        // Without one of its own, and two discrete rows with their line, which is the usual one where the next is on another page.
        let d = &mut app.docs[0];
        d.dig_mut(0).color = None;
        while d.osc.digital.len() < 60 {
            let c = d.osc.digital[0].clone();
            d.osc.digital.push(c);
            d.digital_visible.push(true);
        }
        let plan = app.osc_plan(0, &dev, &setup);
        let out = ctx.run(egui::RawInput::default(), |ctx| app.paint_osc_slice(ctx, 0, &plan, 0, 0.0));
        assert!(bars(&out, crate::theme::DISCRETE_BAR) > 0 && bars(&out, crate::theme::TEXT) == 0, "grey by default");
        let lines = |col: Color32| out.shapes.iter().filter(|s| matches!(&s.shape, egui::Shape::LineSegment { points, stroke } if stroke.color == eframe::epaint::ColorMode::Solid(col) && points[0].y == points[1].y && points[1].x - points[0].x > 300.0)).count();
        assert!(plan.pages > 1);
        // 59 lines between the 60 rows, less the one at every page's end among them.
        let ends = 59 - lines(crate::theme::DISCRETE_LINE);
        assert!((1..plan.pages).contains(&ends), "{ends} ends of {} pages", plan.pages);
    }

    #[test]
    fn renders_an_oscillogram_page_with_frame_and_header() {
        let mut app = demo_app();
        let setup = PageSetup::default();
        let dev = Device::sheet(&setup, 48.0);
        let job = app.print_job(0, dev, setup);
        assert!(matches!(job.pages[0], PageKind::Osc(0)));
        let fonts = egui::FontDefinitions::default();
        let c = app.render_page(&fonts, &job, 0, false);
        assert_eq!((c.w, c.h), (dev.w, dev.h));
        let r = dev.margin_rect(&setup);
        assert_eq!(c.get(r.min.x as usize + 5, r.min.y as usize), [0, 0, 0], "the frame");
        assert_eq!(c.get(2, 2), [255, 255, 255], "the paper margin");
        let header = (r.min.x as usize..r.max.x as usize).filter(|&x| c.get(x, r.min.y as usize - 6) != [255, 255, 255]).count();
        assert!(header > 10, "the header band above R");
        let ink = (r.min.y as usize + 2..r.max.y as usize - 2).filter(|&y| c.get(r.min.x as usize + 40, y) != [255, 255, 255]).count();
        assert!(ink > 0, "lanes are drawn inside R");
        // A diagram page renders without panicking.
        app.docs[0].print_ticks = [false, true, true, true, true];
        let job = app.print_job(0, dev, setup);
        assert_eq!(job.pages.len(), 4);
        for i in 0..job.pages.len() {
            let c = app.render_page(&fonts, &job, i, true);
            assert_eq!((c.w, c.h), (dev.w, dev.h));
        }
    }

}

#[cfg(test)]
mod hviz_tests {
    use super::*;
    use crate::testkit::demo_app;

    /// A shown ГВ prints on its lane (the screen's drawing runs in print too).
    /// #304: the printed slice starts at the view's first sample as it is; no clamp to the last screenful the print
    /// width allows. A first sample past that screenful prints from there.
    #[test]
    fn the_printed_slice_starts_at_the_views_first_sample_unclamped() {
        let page = |from_end: usize| {
            let mut app = demo_app();
            app.geo.view_width = 400.0;
            let setup = PageSetup::default();
            let dev = Device::sheet(&setup, 100.0);
            let n = app.docs[0].osc.sample_count();
            assert!(n > 40, "the demo record is long enough");
            app.docs[0].first = n - from_end;
            let job = app.print_job(0, dev, setup);
            app.render_page(&egui::FontDefinitions::default(), &job, 0, false).px
        };
        // 400 px holds about ten samples: both firsts lie past the last screenful, and each prints from itself.
        assert!(page(1) != page(3), "the first sample is not pulled down to the last screenful");
    }

    #[test]
    fn horizontal_vizirs_are_printed() {
        let reddest_row = |app: &mut App| {
            let setup = PageSetup::default();
            let dev = Device::sheet(&setup, 100.0);
            let job = app.print_job(0, dev, setup);
            let c = app.render_page(&egui::FontDefinitions::default(), &job, 0, false);
            let near = |p: [u8; 3]| i32::from(p[0]) > i32::from(p[1]) + 40 && i32::from(p[0]) > i32::from(p[2]) + 40 && (i32::from(p[1]) - i32::from(p[2])).abs() < 30;
            (0..c.h).map(|y| (0..c.w).filter(|&x| near(c.get(x, y))).count()).max().unwrap_or(0)
        };
        let mut app = demo_app();
        let without = reddest_row(&mut app);
        let d = &mut app.docs[0];
        let (lo, hi) = crate::lanes::chan_range(d, 0);
        d.hviz[0] = crate::app::HVizir { shown: true, chan: Some(crate::app::ChanKey::Analog(0)), value: (lo + hi) / 2.0 };
        let with = reddest_row(&mut app);
        assert!(with > without + 200, "a red line across the plot: {with} vs {without}");
    }

    /// #405: a horizontal visor on a formula channel prints on its lane too.
    #[test]
    fn a_horizontal_vizir_on_a_computed_channel_is_printed() {
        let reddest_row = |app: &mut App| {
            let setup = PageSetup::default();
            let dev = Device::sheet(&setup, 100.0);
            let job = app.print_job(0, dev, setup);
            let c = app.render_page(&egui::FontDefinitions::default(), &job, 0, false);
            let near = |p: [u8; 3]| i32::from(p[0]) > i32::from(p[1]) + 40 && i32::from(p[0]) > i32::from(p[2]) + 40 && (i32::from(p[1]) - i32::from(p[2])).abs() < 30;
            (0..c.h).map(|y| (0..c.w).filter(|&x| near(c.get(x, y))).count()).max().unwrap_or(0)
        };
        let mut app = demo_app();
        app.append_computed(&[("X".into(), "Ua*2".into())]).unwrap();
        let without = reddest_row(&mut app);
        let d = &mut app.docs[0];
        let (lo, hi) = d.computed[0].shown_series().iter().filter(|v| v.is_finite()).fold((f64::MAX, f64::MIN), |(l, h), &v| (l.min(v), h.max(v)));
        d.hviz[0] = crate::app::HVizir { shown: true, chan: Some(crate::app::ChanKey::Computed(0)), value: (lo + hi) / 2.0 };
        let with = reddest_row(&mut app);
        assert!(with > without + 200, "a red line across the plot: {with} vs {without}");
    }
}

#[cfg(test)]
mod dump {
    use super::*;
    use crate::app::Command;
    use crate::testkit::demo_app;

    #[test]
    fn header_name_cuts_four_characters() {
        use std::path::Path;
        assert_eq!(header_name(Some(Path::new("/data/DOC_1999.cfg"))), "DOC_1999");
        assert_eq!(header_name(Some(Path::new("/data/rec.osc2"))), "rec.", "four characters, not the extension");
        assert_eq!(header_name(Some(Path::new("/data/a.b"))), "");
        assert_eq!(header_name(None), "", "an unsaved document");
    }

    /// Critical (review 1 of #229): the page setup takes margins that leave a margin rectangle a few pixels wide or none
    /// (comdlg32 does). The oscillogram page planned a slice thousands of times taller than the page and rasterised it
    /// at a pixel a point (gigabytes), and `frame` indexed past the canvas at its edge.
    #[test]
    fn narrow_margin_rectangles_render_in_bounded_memory() {
        // The raster of a slice 1000 x 323 666 pt drawn at k = 0.0058 (R 27 px wide at 600 dpi) stays small; before, the
        // supersampling `ceil(1/k)` made it 1000 x 323 666 px.
        let size = Vec2::new(1000.0, 323_666.0);
        let k = 0.0058;
        let ss = slice_oversample(size, k);
        assert!(size.x * size.y * (k * ss) * (k * ss) <= SLICE_RASTER_MAX_PX * 1.01, "{ss}");
        assert_eq!(slice_oversample(Vec2::new(1000.0, 3000.0), 0.5), 2.0, "a normal slice keeps ceil(1 / k)");
        // A sheet's slice keeps it at any view width: a 4K monitor's 4000 pt, R 735 px wide at 110 dpi, A4's aspect.
        let wide = Vec2::new(4000.0, 4000.0 * std::f32::consts::SQRT_2);
        assert_eq!(slice_oversample(wide, 735.0 / 4000.0), (4000.0f32 / 735.0).ceil());
        // The oscillogram pages under the margins that leave 27 px or nothing (110 dpi: the preview's sheet): the plan
        // is huge but the raster is bounded. The empty rectangle renders at once and is the sheet; the 27 px wide one
        // (which hits the cap, ~16 Mpx and most of 10 s to rasterise) is checked through the plan's arithmetic.
        let mut app = demo_app();
        app.docs[0].print_ticks = [true, false, false, false, false];
        let setup = PageSetup { margins: [21000, 2000, 0, 0], portrait: true, at_100: false };
        let job = app.print_job(0, Device::sheet(&setup, 110.0), setup);
        let c = app.render_page(&egui::FontDefinitions::default(), &job, 0, false);
        assert_eq!((c.w, c.h), (job.dev.w, job.dev.h), "the page is the sheet");
        let setup = PageSetup { margins: [10450, 2000, 10450, 2000], portrait: true, at_100: false };
        let job = app.print_job(0, Device::sheet(&setup, 110.0), setup);
        let rdev = job.dev.margin_rect(&job.setup);
        assert!(rdev.width() >= 1.0 && rdev.height() >= 1.0, "a narrow, not an empty, rectangle");
        let size = Vec2::new(job.plan.client_w, job.plan.page_h);
        let ppp = rdev.width().max(1.0).floor() / job.plan.client_w;
        let ss = slice_oversample(size, ppp);
        assert!(size.y > 4.0 * size.x, "the capped aspect: {size:?}");
        assert!(ss < (1.0 / ppp).ceil(), "the cap binds: {ss}");
        assert!(size.x * size.y * (ppp * ss) * (ppp * ss) <= SLICE_RASTER_MAX_PX * 1.01, "{ss}");
    }

    /// A printed page does not depend on the screen's display scale: the same page at DPI 96 and 158 has the same
    /// plan and the same shapes (fonts, rows, header).
    #[test]
    fn a_printed_page_does_not_depend_on_the_display_scale() {
        let page = |dpi: u32| {
            crate::dpi::set(dpi);
            let mut app = demo_app();
            let setup = PageSetup::default();
            let dev = Device::sheet(&setup, 96.0);
            let job = app.print_job(0, dev, setup);
            let ctx = egui::Context::default();
            ctx.set_fonts(crate::app_fonts());
            let out = ctx.run(egui::RawInput::default(), |ctx| app.paint_osc_slice(ctx, 0, &job.plan, 0, 0.0));
            let shapes: Vec<String> = out.shapes.iter().map(|s| match &s.shape {
                egui::Shape::Text(t) => format!("{:?} {} {:?}", t.pos, t.galley.text(), t.galley.size()),
                other => format!("{:?}", other.visual_bounding_rect()),
            }).collect();
            // The whole sheet, header band and footer included, with its page number.
            app.docs[0].print_ticks = [true, true, false, false, false];
            let job2 = app.print_job(0, Device::sheet(&PageSetup::default(), 96.0), PageSetup::default());
            let sheet = app.render_page(&crate::app_fonts(), &job2, 0, false);
            let plan = job.plan;
            crate::dpi::set(96);
            (plan, shapes, sheet)
        };
        let (a, sa, pa) = page(96);
        let (b, sb, pb) = page(158);
        assert_eq!(a, b, "the plan");
        assert_eq!(sa, sb, "the painted page");
        assert_eq!((pa.w, pa.h), (pb.w, pb.h));
        let diff = pa.px.iter().zip(&pb.px).filter(|(x, y)| x != y).count();
        assert_eq!(diff, 0, "the whole sheet (header and footer too) is the same at DPI 96 and 158: {diff} pixels differ");
    }

    /// #464: a printed record has its own document's lane height, time unit and grid, whichever document is active:
    /// the demo twice, the second with taller lanes, its ruler in samples and no grid, the first active.
    #[test]
    fn a_printed_record_has_its_own_documents_lane_height_unit_and_grid() {
        crate::dpi::set(96);
        let mut app = demo_app();
        app.dispatch(Command::Demo);
        app.docs[1].set_y_analog(300.0);
        app.docs[1].set_ruler(crate::app::TimeUnit::Samples, false);
        app.active = Some(0);
        let setup = PageSetup::default();
        let ms = format!(" {}", crate::i18n::tr("unit-ms"));
        let printed = |app: &App, di: usize| {
            let job = app.print_job(di, Device::sheet(&setup, 96.0), setup);
            let ctx = egui::Context::default();
            ctx.set_fonts(crate::app_fonts());
            let out = ctx.run(egui::RawInput::default(), |ctx| app.paint_osc_slice(ctx, di, &job.plan, 0, 0.0));
            let grid = out.shapes.iter().any(|s| matches!(&s.shape, egui::Shape::LineSegment { stroke, .. } if stroke.color == eframe::epaint::ColorMode::Solid(crate::theme::GRID)));
            let in_ms = out.shapes.iter().any(|s| matches!(&s.shape, egui::Shape::Text(t) if t.galley.text().ends_with(&ms)));
            (job.plan.pages, grid, in_ms)
        };
        let (first, second) = (printed(&app, 0), printed(&app, 1));
        assert_eq!((first.1, first.2), (true, true), "the active document: its grid, in ms");
        assert_eq!((second.1, second.2), (false, false), "the other document: no grid, in samples");
        assert!(second.0 > first.0, "the other document's taller lanes take more pages: {first:?} {second:?}");
    }

    /// #645: the page has the document's step; an automatic one is that of the page's own scale.
    #[test]
    fn a_printed_scale_has_the_documents_step() {
        use crate::ruler::Step;
        crate::dpi::set(96);
        let _iso = crate::i18n::isolate();
        let setup = PageSetup::default();
        let printed = |step: Step, at_100: bool| {
            let mut app = demo_app();
            let d = app.active_doc_mut().unwrap();
            (d.xscale, d.first, d.ruler_step) = (Some(0.5), 7, step);
            app.dispatch(Command::AreaScale(200));
            let job = app.print_job(0, Device::sheet(&setup, 96.0), PageSetup { at_100, ..setup });
            let ctx = egui::Context::default();
            ctx.set_fonts(crate::app_fonts());
            let out = ctx.run(egui::RawInput::default(), |ctx| app.paint_osc_slice(ctx, 0, &job.plan, 0, 0.0));
            out.shapes.iter().filter_map(|s| if let egui::Shape::Text(t) = &s.shape { Some(t.galley.text().to_owned()).filter(|t| t.ends_with(" Т") || t.ends_with(" мс")) } else { None }).collect::<Vec<_>>()
        };
        let step = |t: &[String]| {
            let v: Vec<i32> = t.iter().map(|t| t.split(' ').next().unwrap().parse().unwrap()).collect();
            assert!(v.len() > 1 && v.windows(2).all(|w| w[1] - w[0] == v[1] - v[0]) && v[0] % (v[1] - v[0]) == 0, "{t:?}");
            v[1] - v[0]
        };
        assert!(printed(Step::Periods, false).iter().all(|t| t.ends_with(" Т")));
        assert_eq!(step(&printed(Step::Time(7000), false)) % 7, 0);
        // With the channel area's 200 % a millisecond is twice as wide, and so are the texts.
        assert_eq!([false, true].map(|at_100| step(&printed(Step::Auto, at_100))), [5, 5]);
    }

    /// The printed plot's grid stands on the ruler's labelled major ticks, as on the screen (no GRID-coloured vertical
    /// line anywhere else).
    #[test]
    fn the_printed_grid_follows_the_labelled_ticks() {
        crate::dpi::set(96);
        // A wide view, and a narrow one whose panel the 40 % cap narrows on paper as on the screen.
        for width in [None, Some(500.0f32)] {
            let mut app = demo_app();
            app.active_doc_mut().unwrap().show_grid = true;
            if let Some(w) = width {
                app.geo.view_width = w;
                // The demo's lanes are taller than the view: the view shows its vertical bar.
                app.geo.view_rects = Some((Rect::from_min_size(Pos2::ZERO, Vec2::new(w + 17.0, 500.0)), Rect::from_min_size(Pos2::ZERO, Vec2::new(w, 500.0))));
            }
            let setup = PageSetup::default();
            let job = app.print_job(0, Device::sheet(&setup, 96.0), setup);
            let ctx = egui::Context::default();
            ctx.set_fonts(crate::app_fonts());
            let out = ctx.run(egui::RawInput::default(), |ctx| app.paint_osc_slice(ctx, 0, &job.plan, 0, 0.0));
            let left = crate::laneheader::panel_width_in(&app.docs[0], job.plan.client_w);
            if width.is_some() {
                assert!(left < crate::laneheader::panel_width(&app.docs[0]), "the cap binds on a narrow view: {left}");
            }
            let doc = &app.docs[0];
            let scales = crate::ruler::Scales::new(doc, doc.first, doc.xscale.unwrap_or(1.0), (left, job.plan.client_w));
            let want: Vec<f32> = scales.grid().collect();
            assert!(want.len() >= 2 && want[1] - want[0] > 69.0, "the labels' distance: {want:?}");
            let mut got: Vec<f32> = out.shapes.iter().filter_map(|s| match &s.shape {
                egui::Shape::LineSegment { points, stroke } if stroke.color == eframe::epaint::ColorMode::Solid(crate::theme::GRID) && points[0].x == points[1].x => Some(points[0].x.floor()),
                _ => None,
            }).collect();
            got.sort_by(f32::total_cmp);
            got.dedup();
            assert_eq!(got, want, "the grid lines sit on the labelled ticks (view {width:?})");
        }
    }

    /// Under «Print at 100 %» the panel width and the lane-height drag under way are screen state: the page lays the
    /// header out by its own width (design §3.7), so the same page comes out with and without them.
    #[test]
    fn the_panel_width_and_a_drag_in_progress_do_not_change_a_page_printed_at_100() {
        crate::dpi::set(96);
        let page = |drag: bool| {
            let mut app = demo_app();
            if drag {
                app.docs[0].panel_w = Some(crate::lanesize::PANEL_DRAG_MIN);
                app.drags.panel_resize = Some(crate::lanesize::PanelResize { start_x: 10.0, start_w: 100.0, engaged: true, shift: false, ctrl: false, press: Pos2::ZERO, doc: 1, before: None });
                app.drags.lane_resize = Some(crate::lanesize::LaneResize { lanes: vec![vec![crate::app::ChanKey::Analog(0)]], start_y: 5.0, start_h: 90.0, min_h: 58.0, engaged: true, shift: false, ctrl: false, press: Pos2::ZERO, doc: 1, before: Box::new(app.docs[0].lane_view_state()) });
            }
            let setup = PageSetup { at_100: true, ..PageSetup::default() };
            let job = app.print_job(0, Device::sheet(&setup, 96.0), setup);
            let ctx = egui::Context::default();
            ctx.set_fonts(crate::app_fonts());
            let out = ctx.run(egui::RawInput::default(), |ctx| app.paint_osc_slice(ctx, 0, &job.plan, 0, 0.0));
            format!("{:?}", out.shapes)
        };
        let plain = page(false);
        assert!(plain.len() > 1000);
        assert!(plain == page(true), "the page is the same with the panel width set and a drag under way");
    }

    /// #257: the oscillogram's print plan scales by the view's client width (`GetClientRect`),
    /// which leaves out the vertical scroll bar, not by the whole view's width.
    #[test]
    fn the_print_plan_reads_the_client_width_without_the_vertical_bar() {
        let mut app = demo_app();
        let setup = PageSetup::default();
        let dev = Device::sheet(&setup, 110.0);
        app.geo.view_width = 1234.0;
        app.geo.view_rects = Some((Rect::from_min_size(Pos2::ZERO, Vec2::new(1234.0, 500.0)), Rect::from_min_size(Pos2::ZERO, Vec2::new(1217.0, 500.0))));
        let plan = app.osc_plan(0, &dev, &setup);
        assert_eq!(plan.client_w, 1217.0, "the plot's width, the bar left out");
        // The page's height in client px follows the same ratio R = printable width / client width.
        let rmar = dev.margin_rect(&setup);
        let r = (rmar.width() / dev.k()).floor() / 1217.0;
        assert_eq!(plan.page_h, ((rmar.height() / dev.k()).floor() / r).floor());
        // No view drawn yet: the width that was set.
        app.geo.view_rects = None;
        assert_eq!(app.osc_plan(0, &dev, &setup).client_w, 1234.0);
    }

    /// #277: a margin rectangle more than four times taller than wide (80 mm left and right on A4 portrait) on a view
    /// wider than about 1730 pt used to cap the supersampling below `⌈1 / k⌉`, so a one-pixel line fell under a pixel a
    /// point and printed paler. The supersampling is kept (the slice drawn in bands), its memory bounded.
    #[test]
    fn a_tall_narrow_slice_on_a_wide_view_keeps_full_supersampling_in_bounded_bands() {
        let setup = PageSetup { margins: [8000, 2000, 8000, 2000], portrait: true, at_100: false };
        let dev = Device::sheet(&setup, 110.0);
        let rdev = dev.margin_rect(&setup);
        for view in [1800.0f32, 2560.0, 4000.0] {
            let (w_scr, h_scr) = ((rdev.width() / dev.k()).floor(), (rdev.height() / dev.k()).floor());
            let page_h = (h_scr / (w_scr / view)).floor();
            let size = Vec2::new(view, page_h);
            assert!(size.y > 4.0 * size.x, "the capped aspect: {size:?}");
            let ppp = rdev.width().floor() / view;
            let ss = slice_oversample(size, ppp);
            assert_eq!(ss, (1.0 / ppp).ceil(), "view {view}: every line keeps at least a pixel");
            assert!(ppp * ss >= 1.0);
            // The raster is drawn in bands, each within the bound.
            let w_ras = (size.x * ppp * ss).round() as usize;
            let rows = slice_band_rows(w_ras, ss, SLICE_BAND_PX);
            assert!(rows >= 1 && (rows * w_ras) as f32 * ss <= SLICE_BAND_PX * 1.01, "{rows} rows of {w_ras} x {ss}");
        }
    }

    /// The bands of a slice join to the image the whole slice gives: a thin line crossing a band's edge stays whole.
    #[test]
    fn a_slice_drawn_in_bands_equals_the_slice_drawn_whole() {
        let mut app = demo_app();
        app.docs[0].print_ticks = [true, false, false, false, false];
        let setup = PageSetup::default();
        let job = app.print_job(0, Device::sheet(&setup, 60.0), setup);
        let fonts = egui::FontDefinitions::default();
        let k = job.dev.margin_rect(&job.setup).width().floor() / job.plan.client_w;
        assert!(k < 1.0, "a shrunk slice: {k}");
        let scene = app.page_scene(&fonts, &job, 0, false, Target::Raster);
        let whole = scene.rasterise_banded(SLICE_BAND_PX);
        // Bands of a few output rows (the band's pixels bound: a few rows of the supersampled raster).
        let ss = slice_oversample(Vec2::new(job.plan.client_w, job.plan.page_h), k);
        let w_ras = (job.plan.client_w * k * ss).round();
        let banded = scene.rasterise_banded(w_ras * ss * 7.0);
        assert_eq!((banded.w, banded.h), (whole.w, whole.h));
        let diff = banded.px.iter().zip(&whole.px).filter(|(a, b)| a != b).count();
        // A thin curve at a pixel's edge may flip by float rounding of the band's offset (a few of a thousand pixels);
        // a seam (a missing or doubled row at a band's edge) would show far more.
        assert!(diff * 100 < whole.px.len(), "{diff} of {} pixels differ", whole.px.len());
        // The slice starts at R's corner: its band edges are every 7 rows down from there.
        let r = job.dev.margin_rect(&job.setup);
        let (x0, x1, y0, rows) = (r.min.x as usize, r.max.x as usize, r.min.y as usize, r.height() as usize);
        let seams: usize = (7..rows).step_by(7).map(|y| (x0..x1).filter(|&x| banded.get(x, y0 + y) != whole.get(x, y0 + y)).count()).sum();
        assert!(seams * 100 < (x1 - x0) * (rows / 7), "{seams} differing pixels on the band edges");
    }

    #[test]
    fn diagram_pages_use_the_integer_scale() {
        assert_eq!([150.0, 300.0, 600.0, 1200.0].map(diagram_scale), [1.0, 3.0, 6.0, 12.0]);
        // The vector diagram counts circles from R in printer pixels.
        assert_eq!(crate::diagram::vector_circles(150.0), 4);
        assert_eq!(crate::diagram::vector_circles(150.0 * diagram_scale(600.0)), 10);
    }

    /// The diagram scale does not divide by the system dpi (#370): at 125 % a 600 dpi printer gives scale 6 and, the page
    /// laid out at 100 %, a plane cell of 115 printer pixels, as at 100 %; a 192 dpi one scale 2. The oscillogram page
    /// does not follow the system dpi either (`Device::k` is printer dpi / 96).
    #[test]
    fn the_diagram_scale_does_not_follow_the_system_dpi() {
        for dpi in [96, 120, 158] {
            crate::dpi::set(dpi);
            assert_eq!([150.0, 192.0, 300.0, 600.0].map(diagram_scale), [1.0, 2.0, 3.0, 6.0], "{dpi} dpi");
            let cell = crate::dpi::with_dpi_zoom(96, 1.0, || crate::diagram::plane_scale_s(400, 300, 1.0, [30.0, 0.0], diagram_scale(600.0)).cell);
            assert_eq!(cell, 115, "{dpi} dpi");
            assert_eq!(Device::paper((210.0, 297.0), 600.0).k(), 6.25);
        }
        crate::dpi::set(96);
    }

    /// `FV_PRINT_DUMP=<file.pdf> cargo test print_dump` renders the demo job.
    #[test]
    fn print_dump() {
        let Ok(path) = std::env::var("FV_PRINT_DUMP") else { return };
        let mut app = demo_app();
        // `FV_PRINT_RECORD=<file.cfg>`: that record instead of the demo, most of it on the page's width.
        if let Ok(cfg) = std::env::var("FV_PRINT_RECORD") {
            let dat = std::fs::read(std::path::Path::new(&cfg).with_extension("dat")).unwrap();
            let osc = fvb_core::comtrade::parse(std::fs::read_to_string(&cfg).unwrap().trim_start_matches('\u{FEFF}'), &dat).unwrap();
            let f = 900.0 / (25.0 * osc.sample_count() as f64);
            app.docs.clear();
            app.add_doc(crate::app::Doc::new(osc, "record".into()));
            app.docs[0].xscale = Some(f);
        }
        app.docs[0].print_ticks = [true, true, true, true, true];
        app.docs[0].main_cursor = 300;
        // A bottom-docked frequency pane as on screen (its aspect tiles the page).
        app.geo.pane_canvas.push((crate::app::PaneId::FREQUENCY, Rect::from_min_size(Pos2::ZERO, Vec2::new(1300.0, 200.0))));
        // `FV_PRINT_AXIS=1`: an added time axis that counts from visor 1, shown on sample 40 (#357).
        if std::env::var("FV_PRINT_AXIS").is_ok_and(|v| v == "1") {
            let d = &mut app.docs[0];
            (d.main_cursor, d.v_shown[0], d.xscale) = (40, true, Some(0.25));
            d.selection = [crate::app::ChanKey::Analog(1)].into();
            d.add_axis("Від візира 1", crate::app::TimeUnit::Milli, crate::timeaxis::AxisZero::Visor(0), true);
        }
        // `FV_PRINT_ZOOM=1.5` (item 35), `FV_PRINT_AT_100=1` («Print at 100 %») and `FV_PRINT_PNG=<file.png>` (the first
        // page as a picture, 120 dpi sheet) for looking at a page (#395).
        app.set_area_zoom(std::env::var("FV_PRINT_ZOOM").ok().and_then(|z| z.parse().ok()).unwrap_or(1.0));
        let setup = PageSetup { at_100: std::env::var("FV_PRINT_AT_100").is_ok_and(|v| v == "1"), ..PageSetup::default() };
        let dev = Device::sheet(&setup, 150.0);
        let job = app.print_job(0, dev, setup);
        // The program's own faces, as Save to PDF prints them.
        let fonts = crate::app_fonts();
        if let Ok(png) = std::env::var("FV_PRINT_PNG") {
            let c = app.preview_canvas(&fonts, &job, 0, true, [840, 1188]);
            let rgba: Vec<u8> = c.px.iter().flat_map(|p| [p[0], p[1], p[2], 255]).collect();
            std::fs::write(png, crate::util::png_rgba(c.w as u32, c.h as u32, &rgba)).unwrap();
        }
        let pdf = app.job_pdf(&fonts, &job).unwrap();
        std::fs::write(path, pdf).unwrap();
    }

    // ---- The Scene (#263, U2) ------------------------------------------------------------------------------------

    /// The 1-device-px black frame as pixels, as it was.
    fn legacy_frame(c: &mut Canvas, r: Rect) {
        if c.w == 0 || c.h == 0 || r.max.x <= r.min.x || r.max.y <= r.min.y {
            return;
        }
        let (x0, y0) = (r.min.x.max(0.0) as usize, r.min.y.max(0.0) as usize);
        let (x1, y1) = ((r.max.x as usize).min(c.w).saturating_sub(1), (r.max.y as usize).min(c.h).saturating_sub(1));
        if x0 > x1 || y0 > y1 {
            return;
        }
        for x in x0..=x1 {
            c.px[y0 * c.w + x] = [0; 3];
            c.px[y1 * c.w + x] = [0; 3];
        }
        for y in y0..=y1 {
            c.px[y * c.w + x0] = [0; 3];
            c.px[y * c.w + x1] = [0; 3];
        }
    }

    /// Today's `render_page` as it was before the page became a scene: the oracle of the raster target.
    impl App {
        /// Oscillogram slice `slice` of the job at `k` px a point; below a pixel a point drawn supersampled and shrunk
        /// keeping ink, in bands of at most `band_px` raster pixels (#277: the whole slice's raster of a view much wider
        /// than the margin rectangle would not fit in memory, so it is drawn a band of output rows at a time).
        pub(super) fn legacy_slice_image(&self, fonts: &egui::FontDefinitions, job: &Job, slice: usize, k: f32, band_px: f32) -> Canvas {
            let plan = &job.plan;
            let size = Vec2::new(plan.client_w, plan.page_h);
            let (w, h) = (((size.x * k).round() as usize).max(1), ((size.y * k).round() as usize).max(1));
            if k >= 1.0 {
                return raster::render(size, k, Some(fonts), |ctx| self.paint_osc_slice(ctx, job.di, plan, slice, 0.0));
            }
            let ss = slice_oversample(size, k);
            let w_ras = ((size.x * k * ss).round() as usize).max(1);
            let rows = slice_band_rows(w_ras, ss, band_px);
            // Bands of whole output rows: each source row block is exactly `ss` raster rows, a band's edge or none.
            let mut out = Canvas::white(w, h);
            for a in (0..h).step_by(rows) {
                let b = (a + rows).min(h);
                let band = Vec2::new(size.x, (b - a) as f32 / k);
                let img = raster::render(band, k * ss, Some(fonts), |ctx| self.paint_osc_slice(ctx, job.di, plan, slice, a as f32 / k)).shrink_ink(w, b - a);
                out.px[a * w..b * w].copy_from_slice(&img.px);
            }
            out
        }

        /// Render page `idx` of a job.
        pub(super) fn legacy_render_page(&mut self, fonts: &egui::FontDefinitions, job: &Job, idx: usize, preview: bool) -> Canvas {
                    let (dev, plan) = (&job.dev, &job.plan);
            let k = dev.k();
            let rdev = dev.margin_rect(&job.setup);
            let r_scr = Rect::from_min_max(rdev.min / k, rdev.max / k);
            let page_scr = Vec2::new(dev.w as f32 / k, dev.h as f32 / k);
            let this = &*self;
            let mut canvas = raster::render(page_scr, k, Some(fonts), |ctx| this.paint_decor(ctx, job, r_scr, idx));
            let (rw, rh) = (rdev.width().max(1.0) as usize, rdev.height().max(1.0) as usize);
            match job.pages[idx] {
                // A margin rectangle with no width or height has no slice (an empty R holds no picture).
                PageKind::Osc(_) if rdev.width() < 1.0 || rdev.height() < 1.0 => {}
                PageKind::Osc(slice) => {
                    let ppp = rw as f32 / plan.client_w;
                    // Shrunk below a pixel a point (the preview): drawn at about
                    // a pixel a point and shrunk keeping ink. GDI draws every
                    // line at the scale shown in its full colour; a pixel-centre
                    // test would drop the thin ones in a beat pattern, an
                    // average would pale them.
                    // At `k` px a point, every 1 px line kept in its colour.
                    // (Before #263 / U7 a real print above 136 dpi drew the slice as a 136-ppi bitmap stretched onto R;
                    // the bitmap went with the GDI print, so the oracle draws every slice at `ppp`.)
                    let img = this.legacy_slice_image(fonts, job, slice, ppp, SLICE_BAND_PX);
                    canvas.blit(&Canvas::white(rw, rh), rdev.min.x as i64, rdev.min.y as i64);
                    let img = if img.h > rh { crop(&img, rw, rh) } else { img };
                    canvas.blit(&img, rdev.min.x as i64, rdev.min.y as i64);
                    legacy_frame(&mut canvas, rdev);
                }
                PageKind::Diagram(pane) => {
                    // The painter at the integer scale ⌊printer dpi / 96⌋ into
                    // all of R, with its print branches.
                    // The preview takes the printer's scale too (its attribute DC
                    // is the printer): the page laid out as on paper, then shown
                    // at the preview's resolution.
                    let s = diagram_scale(job.attrib_dpi);
                    let to_printer = job.attrib_dpi / dev.dpi;
                    let page = (!preview).then(|| rdev.min.to_vec2() * to_printer / s);
                    let size = Vec2::new(rw as f32, rh as f32) * to_printer / s;
                    let kd = s / to_printer;
                    // The vector and frequency pages paint into the page DC with no
                    // clip (their painters set none): on a real print what runs past
                    // R — the vector legend that does not fit (it starts at the
                    // page's own 6s) or the frequency separators — lands on the
                    // sheet (#191). So the page image is the whole sheet with R at `o`.
                    let sheet = page.filter(|_| matches!(pane.kind, Pane::Vector | Pane::Frequency));
                    if let Some(o) = sheet {
                        let whole = Vec2::new(dev.w as f32, dev.h as f32) * to_printer / s;
                        let r = Rect::from_min_size(Pos2::new(o.x, o.y), size);
                        // GDI's pens: none under a device pixel, unfeathered.
                        let img = crate::diagram_ui::with_print_scale(Some(s), page, || crate::diagram_ui::with_print_rect(Some(r), || crate::diagram_ui::with_pixel(1.0 / kd, || raster::crisp(|| self.render_diagram(fonts, job.di, pane, whole, kd)))));
                        // The diagram is painted before the header and footer: the
                        // decor stays over it outside R, R is the diagram's.
                        let (x0, y0) = (rdev.min.x as usize, rdev.min.y as usize);
                        for y in 0..canvas.h.min(img.h) {
                            for x in 0..canvas.w.min(img.w) {
                                let inside = x >= x0 && x < x0 + rw && y >= y0 && y < y0 + rh;
                                if inside || canvas.px[y * canvas.w + x] == [255, 255, 255] {
                                    canvas.px[y * canvas.w + x] = img.px[y * img.w + x];
                                }
                            }
                        }
                    } else {
                        // GDI's pens: none under a device pixel, unfeathered.
                        let img = crate::diagram_ui::with_print_scale(Some(s), page, || crate::diagram_ui::with_pixel(1.0 / kd, || raster::crisp(|| self.render_diagram(fonts, job.di, pane, size, kd))));
                        canvas.blit(&img, rdev.min.x as i64, rdev.min.y as i64);
                    }
                }
            }
            canvas
        }
    }

    /// A synthetic job: the Demo record, every tick, a view `client_w` points wide.
    fn scene_app(client_w: f32) -> App {
        let mut app = demo_app();
        app.docs[0].print_ticks = [true; 5];
        app.geo.view_width = client_w;
        app.geo.view_rects = None;
        app.geo.pane_canvas.push((PaneId::CIRCLE, Rect::from_min_size(Pos2::ZERO, Vec2::new(437.0, 301.0))));
        app
    }

    fn page_of(job: &Job, pane: PaneId) -> usize {
        job.pages.iter().position(|p| *p == PageKind::Diagram(pane)).expect("the page is in the job")
    }

    fn differing(a: &Canvas, b: &Canvas) -> usize {
        assert_eq!((a.w, a.h), (b.w, b.h));
        let bad: Vec<usize> = (0..a.px.len()).filter(|&i| a.px[i] != b.px[i]).collect();
        if let (Some(&f), Some(&l)) = (bad.first(), bad.last()) {
            eprintln!("differences from ({}, {}) to ({}, {}); first old {:?} new {:?}", f % a.w, f / a.w, l % a.w, l / a.w, a.px[f], b.px[f]);
        }
        bad.len()
    }

    /// The oscillogram slice sits at the same place on the vector page as on the raster preview: egui lays the slice out
    /// (label and value columns measured by glyph advances rounded to the capture's pixels), so a vector slice captured
    /// at the page's own low density (110 dpi: half a pixel a point) was laid out on coarse metrics and its time axis sat
    /// about 6 device px left of the preview's. Both targets capture below one pixel a point at the same supersampling now.
    /// The vertical grid lines of both targets, in device px, are the same.
    #[test]
    fn the_vector_slice_sits_where_the_raster_previews_does() {
        let fonts = crate::app_fonts();
        let mut app = scene_app(1700.0);
        let setup = PageSetup::default();
        let verticals = |sc: &Scene| {
            let l = sc.layers.iter().find(|l| l.clip.is_some() && l.size.y > 100.0).expect("the slice layer");
            let mut xs: Vec<f32> = l
                .shapes
                .iter()
                .filter_map(|cs| match &cs.shape {
                    egui::Shape::LineSegment { points, .. } if (points[0].x - points[1].x).abs() < 1e-3 && (points[0].y - points[1].y).abs() > 50.0 => Some(l.offset.x + points[0].x * l.scale),
                    _ => None,
                })
                .collect();
            xs.sort_by(f32::total_cmp);
            xs.dedup_by(|a, b| (*a - *b).abs() < 0.01);
            xs
        };
        for dpi in [110.0, 150.0, 300.0] {
            let job = app.print_job(0, Device::sheet(&setup, dpi), setup);
            let raster = verticals(&app.page_scene(&fonts, &job, 0, true, Target::Raster));
            let vector = verticals(&app.page_scene(&fonts, &job, 0, true, Target::Vector));
            assert!(raster.len() > 10, "{dpi} dpi: the grid's lines: {}", raster.len());
            assert_eq!(raster.len(), vector.len(), "{dpi} dpi");
            assert!(raster.iter().zip(&vector).all(|(a, b)| (a - b).abs() < 0.01), "{dpi} dpi: raster {:?} vector {:?}", &raster[..3], &vector[..3]);
        }
    }

    /// The raster target is today's `render_page`, at a client width of 1700 pt (a wide monitor: the slice is drawn at
    /// 0.4 px a point and supersampled), for every kind of page, in the preview and on a real print. Pixel-identical:
    /// the layers are tessellated and drawn by the same code at the same density and the shrink is the same.
    #[test]
    fn the_raster_target_reproduces_the_pages_of_today() {
        let fonts = egui::FontDefinitions::default();
        let mut app = scene_app(1700.0);
        let setup = PageSetup::default();
        let (osc, circle, vector) = (PageKind::Osc(0), PageKind::Diagram(PaneId::CIRCLE), PageKind::Diagram(PaneId::VECTOR));
        for (dpi, preview, only) in [(110.0, true, None), (110.0, false, None), (150.0, false, Some([circle, vector])), (300.0, false, Some([osc, osc]))] {
            let job = app.print_job(0, Device::sheet(&setup, dpi), setup);
            assert!(job.pages.len() >= 5, "an oscillogram page and four diagrams");
            for i in 0..job.pages.len() {
                if only.is_some_and(|o| !o.contains(&job.pages[i])) {
                    continue;
                }
                let old = app.legacy_render_page(&fonts, &job, i, preview);
                let new = app.render_page(&fonts, &job, i, preview);
                assert_eq!(differing(&old, &new), 0, "page {i} at {dpi} dpi, preview {preview}");
            }
        }
    }

    /// Where the decor and a diagram overlap the old merge kept the decor's pixel and the layers blend the decor over
    /// the diagram: the only difference the raster target is allowed (a legend that runs past R into the header, with
    /// the header's antialiased edge on top of it). A diagram that stays inside R shows none.
    #[test]
    fn a_diagram_inside_r_and_the_decor_do_not_overlap() {
        let fonts = egui::FontDefinitions::default();
        let mut app = scene_app(1700.0);
        let setup = PageSetup::default();
        let job = app.print_job(0, Device::sheet(&setup, 110.0), setup);
        let freq = page_of(&job, PaneId::FREQUENCY);
        let scene = app.page_scene(&fonts, &job, freq, false, Target::Raster);
        // The diagram layer first, the decor over it; the decor paints nothing inside R.
        assert_eq!(scene.layers.len(), 2);
        let r = job.dev.margin_rect(&job.setup);
        let inside = scene.layers[1].shapes.iter().filter(|s| s.shape.visual_bounding_rect().intersects(Rect::from_min_max(r.min / job.dev.k() + Vec2::splat(2.0), r.max / job.dev.k() - Vec2::splat(2.0)))).count();
        assert_eq!(inside, 0, "the decor stays outside R");
    }

    /// A page's layers carry their scales, offsets and clips (§2.1): an oscillogram page is the decor at `k`, a white
    /// R, the slice (clip R, the scale R's width over the client width, oversampled below a pixel a point), the frame
    /// in device pixels; a diagram page the diagram and the decor.
    #[test]
    fn a_pages_layers_carry_their_scales_and_clips() {
        let fonts = egui::FontDefinitions::default();
        let mut app = scene_app(1700.0);
        let setup = PageSetup::default();
        let job = app.print_job(0, Device::sheet(&setup, 110.0), setup);
        let (dev, r) = (job.dev, job.dev.margin_rect(&job.setup));
        let k = dev.k();
        assert_eq!(job.pages[0], PageKind::Osc(0));
        let s = app.page_scene(&fonts, &job, 0, true, Target::Raster);
        assert_eq!(s.size, (dev.w, dev.h));
        assert_eq!(s.layers.len(), 4);
        let [decor, white, slice, frame] = &s.layers[..] else { unreachable!() };
        assert_eq!((decor.scale, decor.offset, decor.clip, decor.oversample), (k, Vec2::ZERO, None, 1.0));
        assert!((decor.size - Vec2::new(dev.w as f32 / k, dev.h as f32 / k)).length() < 1e-3);
        assert_eq!((white.scale, white.clip, white.crisp), (1.0, None, true));
        let ppp = r.width().floor() / job.plan.client_w;
        assert!((slice.scale - ppp).abs() < 1e-4, "R's width over the client width: {} vs {ppp}", slice.scale);
        assert!(slice.scale < 0.7, "a 1700 pt view shows at well under a pixel a point");
        assert_eq!((slice.offset, slice.clip), (r.min.to_vec2(), Some(r)));
        assert_eq!(slice.oversample, (1.0 / slice.scale).ceil(), "every line keeps at least a pixel");
        assert_eq!(slice.size, Vec2::new(job.plan.client_w, job.plan.page_h));
        assert!(slice.replaces());
        assert_eq!((frame.scale, frame.offset, frame.clip), (1.0, Vec2::ZERO, None));
        // A real print at 300 dpi: the slice at R's own resolution (more than a pixel a point: not oversampled), no
        // stretched bitmap (#263 / U7).
        let big = app.print_job(0, Device::sheet(&setup, 300.0), setup);
        let s = app.page_scene(&fonts, &big, 0, false, Target::Raster);
        let rb = big.dev.margin_rect(&big.setup);
        let slice = &s.layers[2];
        assert!((slice.scale - rb.width().floor() / big.plan.client_w).abs() < 1e-4);
        assert!(slice.scale > 1.0 && slice.oversample == 1.0 && (slice.density() - slice.scale).abs() < 1e-6, "{} {}", slice.scale, slice.oversample);
        // Diagram pages: the preview's layer is R, clipped to it; a real print's vector page is the sheet, unclipped,
        // a circle page clipped to R.
        let (vector, circle) = (page_of(&job, PaneId::VECTOR), page_of(&job, PaneId::CIRCLE));
        for idx in [vector, circle] {
            let p = app.page_scene(&fonts, &job, idx, true, Target::Raster);
            let d = &p.layers[0];
            assert_eq!((d.offset, d.clip), (r.min.to_vec2(), Some(r)), "the preview's diagram is R");
        }
        let dev150 = Device::sheet(&setup, 150.0);
        let j150 = app.print_job(0, dev150, setup);
        let r150 = dev150.margin_rect(&j150.setup);
        let v = app.page_scene(&fonts, &j150, vector, false, Target::Raster);
        assert_eq!((v.layers[0].offset, v.layers[0].clip), (Vec2::ZERO, None), "a real print's vector page runs past R");
        assert_eq!(v.layers[0].size, Vec2::new(dev150.w as f32, dev150.h as f32), "the whole sheet at s = 1");
        assert_eq!(v.layers.len(), 2);
        let c = app.page_scene(&fonts, &j150, circle, false, Target::Raster);
        assert_eq!((c.layers[0].offset, c.layers[0].clip), (r150.min.to_vec2(), Some(r150)));
        assert_eq!(c.layers.len(), 2, "the diagram, the decor");
        assert!(c.layers[0].crisp);
        let c300 = app.page_scene(&fonts, &big, 3, false, Target::Raster);
        assert_eq!(c300.layers.len(), 2);
        assert_eq!(c300.layers[0].scale, 3.0, "the integer scale over the printer's ratio (1 at the sheet's own dpi)");
        // The vector target keeps shapes only and carries the fonts.
        let v = app.page_scene(&fonts, &job, 0, false, Target::Vector);
        assert!(v.layers.iter().all(|l| l.raster.is_none() && !l.shapes.is_empty()));
        assert!(!v.fonts.is_empty());
        assert!(app.page_scene(&fonts, &job, 0, false, Target::Raster).fonts.is_empty());
    }

    /// A margin rectangle with no width or height has no slice, white R or frame (an empty R holds no picture).
    #[test]
    fn a_page_with_an_empty_margin_rectangle_is_the_decor_alone() {
        let fonts = egui::FontDefinitions::default();
        let mut app = scene_app(1700.0);
        app.docs[0].print_ticks = [true, false, false, false, false];
        let setup = PageSetup { margins: [21000, 2000, 0, 0], portrait: true, at_100: false };
        let job = app.print_job(0, Device::sheet(&setup, 110.0), setup);
        assert_eq!(app.page_scene(&fonts, &job, 0, false, Target::Raster).layers.len(), 1);
    }

    /// The frame is in the page: only what lies on it, whatever R (an empty or inverted R, one at an edge).
    #[test]
    fn the_frame_stays_on_the_page() {
        let on = |shapes: &[egui::Shape]| shapes.iter().all(|s| Rect::from_min_size(Pos2::ZERO, Vec2::new(100.0, 50.0)).expand(0.5).contains_rect(s.visual_bounding_rect()));
        for r in [Rect::from_min_max(Pos2::new(100.0, 10.0), Pos2::new(100.0, 50.0)), Rect::from_min_max(Pos2::new(100.0, 10.0), Pos2::new(130.0, 60.0)), Rect::from_min_max(Pos2::new(40.0, 50.0), Pos2::new(60.0, 50.0)), Rect::from_min_max(Pos2::new(60.0, 40.0), Pos2::new(40.0, 10.0)), Rect::from_min_max(Pos2::new(-5.0, -5.0), Pos2::new(3.0, 3.0)), Rect::from_min_max(Pos2::new(20.0, 10.0), Pos2::new(21.0, 40.0))] {
            assert!(on(&frame_shapes(r, (100, 50))), "{r:?}");
        }
        assert!(frame_shapes(Rect::from_min_max(Pos2::new(100.0, 10.0), Pos2::new(100.0, 50.0)), (100, 50)).is_empty());
    }

    /// (Guards the legacy raster, `Scene::rasterise`, which production no longer draws previews with; the preview's own
    /// guarantee is `thin_lines_keep_their_ink_in_the_smooth_raster`.)
    /// The builder's point 1 of the design: a scene layer under a pixel a point (the slice of a wide view) keeps its
    /// thin lines and its small text however the sampling falls, because the layer is drawn oversampled and shrunk
    /// keeping ink. Twelve 1-pt lines at non-round spacing and an 11-pt line of text at 0.3, 0.5 and 0.7 px a point:
    /// all twelve lines are there (drawn straight at those scales a beat pattern loses some), each in its own colour,
    /// and the text is as tall as the same text at one pixel a point shrunk by the scale, with its strokes in full black.
    /// Captured crisp (unfeathered) like the diagram layers; the slice layer is captured feathered, which only helps
    /// (the measured loss of ink without the oversample is the same failure mode).
    #[test]
    fn thin_lines_and_small_text_keep_their_ink_under_a_pixel_a_point() {
        let ink = |c: &Canvas| (0..c.h).filter(|&y| (0..c.w).any(|x| c.get(x, y) != [255, 255, 255])).collect::<Vec<_>>();
        let drawn = |k: f32, ss: f32, lines: bool| -> Canvas {
            let size = Vec2::new(300.0, 300.0);
            let fonts = egui::FontDefinitions::default();
            let mut layer = raster::crisp(|| {
                raster::capture(size, k, ss, &fonts, |ctx| {
                    let p = ctx.layer_painter(egui::LayerId::background());
                    if lines {
                        for i in 0..12 {
                            let y = 7.3 + 23.17 * i as f32;
                            p.hline(0.0..=300.0, y, Stroke::new(1.0f32, Color32::from_rgb(10, 90, 200)));
                        }
                    } else {
                        p.text(Pos2::new(5.0, 40.3), Align2::LEFT_TOP, "ГЖЩ Hxg", FontId::proportional(11.0), Color32::BLACK);
                    }
                })
            });
            layer.clip = None;
            let (w, h) = ((300.0 * k).round() as usize, (300.0 * k).round() as usize);
            let mut scene = Scene::white(w, h, 96.0);
            scene.layers.push(layer);
            scene.rasterise()
        };
        let text_h = ink(&drawn(1.0, 1.0, false)).len();
        assert!(text_h >= 8, "the reference text is {text_h} rows tall");
        for k in [0.3f32, 0.5, 0.7] {
            let ss = (1.0f32 / k).ceil();
            let c = drawn(k, ss, true);
            let rows = ink(&c);
            // A line a little thicker than a raster pixel (1 pt at a density over 1) may cover two source rows that fall
            // in two output rows: a run of one or two rows, twelve runs.
            let runs = rows.iter().enumerate().filter(|&(i, &y)| i == 0 || rows[i - 1] + 1 != y).count();
            assert_eq!(runs, 12, "k = {k}: every 1-pt line is there ({rows:?})");
            assert!(rows.len() <= 24 && rows.len() >= 12, "k = {k}: {rows:?}");
            assert!(rows.iter().all(|&y| (0..c.w).all(|x| c.get(x, y) == [10, 90, 200])), "k = {k}: each line keeps its colour");
            let t = ink(&drawn(k, ss, false)).len();
            // Keeping ink: the glyph strokes stay full black (drawn straight at that scale they are grey or absent: 0, 0 and 4
            // such pixels here against 35, 33 and 66).
            let c = drawn(k, ss, false);
            let dark = c.px.iter().filter(|p| p.iter().map(|&v| v as u32).sum::<u32>() < 150).count();
            assert!(dark >= 20, "k = {k}: {dark} black pixels in the text");
            assert!(t as f32 >= (text_h as f32 * k).floor() && t as f32 <= (text_h as f32 * k).ceil() + 1.0, "k = {k}: {t} rows of text for {text_h} at one pixel a point");
        }
    }

    /// `preview_pixels` is the last step of the previews' raster path: a sheet already that size is itself, any other is
    /// averaged to it.
    #[test]
    fn preview_pixels_is_the_sheet_or_its_average() {
        let mut sheet = Canvas::white(40, 30);
        sheet.px[5 * 40 + 7] = [0, 0, 0];
        assert_eq!(preview_pixels(&sheet, [40, 30]).px, sheet.px);
        let half = preview_pixels(&sheet, [20, 15]);
        assert_eq!((half.w, half.h), (20, 15));
        assert_eq!(half.px, sheet.shrink(20, 15).px);
        assert_eq!(smooth_factor([800, 1100]), 3);
        assert_eq!(smooth_factor([2000, 3000]), 1);
    }

    /// Work bound of the raster target: a page's plain device-pixel fills (the white R, the frame) are
    /// written into the page directly, so the only accumulators copied from the page are the decor's (and a diagram's):
    /// R at 600 dpi was ~30 Mpx through f32 twice more (a real print's page 2.5 times slower). And the flat context is
    /// built once per thread, not per page. (The oversampled slice of a view wider than R replaces what is under it;
    /// since the 136-ppi bitmap went, #263 / U7, a slice at a pixel a point or more blends like a diagram, so the page is
    /// one at the previews' 110 dpi.)
    #[test]
    fn plain_fills_and_the_flat_context_cost_nothing_per_page() {
        let fonts = egui::FontDefinitions::default();
        let mut app = scene_app(1700.0);
        let setup = PageSetup::default();
        let job = app.print_job(0, Device::sheet(&setup, 110.0), setup);
        let builds = raster::FLAT_BUILDS.with(std::cell::Cell::get);
        let before = raster::BLEND_PIXELS.with(std::cell::Cell::get);
        let scene = app.page_scene(&fonts, &job, 0, false, Target::Raster);
        app.page_scene(&fonts, &job, 0, false, Target::Raster);
        assert!(raster::FLAT_BUILDS.with(std::cell::Cell::get) <= builds + 1, "the flat context is cached");
        assert_eq!(scene.layers.len(), 4);
        let page = job.dev.w * job.dev.h;
        let canvas = scene.rasterise();
        let blended = raster::BLEND_PIXELS.with(std::cell::Cell::get) - before;
        assert_eq!(blended, page, "only the decor is copied through an accumulator ({blended} px for a {page} px page)");
        // R is white and framed all the same.
        let r = job.dev.margin_rect(&job.setup);
        assert_eq!(canvas.get(r.min.x as usize + 9, r.min.y as usize), [0, 0, 0]);
        assert_eq!(canvas.get(r.max.x as usize - 1, r.max.y as usize - 1), [0, 0, 0]);
    }

    // ---- vector mode in the painters (#263, design U3) ----

    /// The page's pixels that carry ink and how many of them have none within `reach` pixels in `other`.
    fn unmatched(a: &Canvas, other: &Canvas, reach: usize) -> (usize, usize) {
        let ink = |c: &Canvas, x: usize, y: usize| c.px[y * c.w + x] != [255, 255, 255];
        let near = |x: usize, y: usize| (y.saturating_sub(reach)..=(y + reach).min(other.h - 1)).any(|yy| (x.saturating_sub(reach)..=(x + reach).min(other.w - 1)).any(|xx| ink(other, xx, yy)));
        let (mut n, mut lost) = (0, 0);
        for y in 0..a.h {
            for x in 0..a.w {
                if ink(a, x, y) {
                    n += 1;
                    lost += usize::from(!near(x, y));
                }
            }
        }
        (n, lost)
    }

    fn scene_paths(s: &Scene) -> Vec<(&egui::epaint::PathShape, f32)> {
        s.layers.iter().flat_map(|l| l.shapes.iter().filter_map(move |c| match &c.shape { egui::Shape::Path(p) => Some((p, l.scale * l.oversample)), _ => None })).collect()
    }

    /// The oscillogram page as vector shapes: the waveform is one PathShape per run (never the raster target's meshes of
    /// 1-px squares), with no more than four points in a device column; the diagram pages hold no mesh of pixels either.
    #[test]
    fn a_vector_page_has_paths_for_the_waveform_and_no_pixel_meshes() {
        let fonts = egui::FontDefinitions::default();
        let mut app = scene_app(1700.0);
        let setup = PageSetup::default();
        let job = app.print_job(0, Device::sheet(&setup, 300.0), setup);
        // A mesh of one-pixel-wide runs, as the aliased series (and the marks, regions, dotted pens) are on the raster
        // target: hundreds of rectangles, each one point wide.
        let pixel_mesh = |l: &Layer| {
            l.shapes.iter().any(|c| match &c.shape {
                egui::Shape::Mesh(m) => m.vertices.len() >= 400 && m.vertices.chunks(4).take(50).all(|q| q.len() == 4 && (q.iter().map(|v| v.pos.x).fold(f32::MIN, f32::max) - q.iter().map(|v| v.pos.x).fold(f32::MAX, f32::min) - 1.0).abs() < 1e-3),
                _ => false,
            })
        };
        let raster = app.page_scene(&fonts, &job, 0, false, Target::Raster);
        assert!(raster.layers.iter().any(pixel_mesh), "the raster target draws the waveform as pixel squares");
        let vector = app.page_scene(&fonts, &job, 0, false, Target::Vector);
        assert!(!vector.layers.iter().any(pixel_mesh), "the vector target has none");
        let paths = scene_paths(&vector);
        assert!(paths.len() >= 3, "a path per run of every lane: {}", paths.len());
        for (p, ppp) in &paths {
            let (lo, hi) = p.points.iter().fold((f32::MAX, f32::MIN), |(lo, hi), q| (lo.min(q.x), hi.max(q.x)));
            let columns = ((hi - lo) * ppp).ceil() + 1.0;
            // Paths that are not series (grid, ticks) have two points; a thinned series at most four a column.
            assert!(p.points.len() as f32 <= 4.0 * columns, "{} points in {columns} device columns", p.points.len());
        }
        for pane in [PaneId::VECTOR, PaneId::FREQUENCY, PaneId::CIRCLE, PaneId::DIFFERENTIAL] {
            let idx = page_of(&job, pane);
            let v = app.page_scene(&fonts, &job, idx, false, Target::Vector);
            assert!(!v.layers.iter().any(pixel_mesh), "{pane:?}: no pixel meshes");
        }
    }

    /// The raster of a vector-mode page against today's, on every page of the demo job at 1700 pt (the slice at 0.4 px a
    /// point), in the preview and on a real print at 150 dpi (the s = 1 diagrams' dots and rings). The same layers, the
    /// painters' geometry differs only in being shapes instead of whole pixels, so the tolerance is geometric: every inked
    /// pixel of one page has ink within one pixel of it on the other, all but a per-page budget (below: the ring's
    /// rounding, the waveform's edge) and the ink totals within 2 % (a stroke 1 pt wide is 1 px wide on both, shrunk
    /// keeping ink).
    #[test]
    fn the_raster_of_a_vector_mode_page_is_todays_within_a_pixel() {
        let fonts = egui::FontDefinitions::default();
        let mut app = scene_app(1700.0);
        let setup = PageSetup::default();
        for (dpi, preview) in [(110.0, true), (150.0, false)] {
            let job = app.print_job(0, Device::sheet(&setup, dpi), setup);
            for i in 0..job.pages.len() {
                let old = app.render_page(&fonts, &job, i, preview);
                let new = scene::with_vector(|| app.page_scene(&fonts, &job, i, preview, Target::Raster)).rasterise();
                let (n_old, lost_old) = unmatched(&old, &new, 1);
                let (n_new, lost_new) = unmatched(&new, &old, 1);
                eprintln!("page {i} ({:?}) at {dpi} dpi: ink {n_old} / {n_new}, unmatched {lost_old} / {lost_new}", job.pages[i]);
                assert!(n_old > 0 && n_new > 0);
                // Per kind of page, measured plus a margin: no vector painter draws on the frequency, circle and
                // differential pages of this job (nothing may differ), the oscillogram's waveforms differ at 0.03 %
                // (budget 0.1 %: a lane that went missing is 0.3 % or more of the page's ink), the vector page's dotted
                // spokes and rings at 0.45 % (budget 0.8 %); the ink totals within 2 % (measured 1.7 % since the channel header's text in Roboto Mono and the sparser grid).
                let budget = match job.pages[i] {
                    PageKind::Osc(_) => 1,
                    PageKind::Diagram(PaneId::VECTOR) => 8,
                    PageKind::Diagram(_) => 0,
                };
                assert!(lost_old * 1000 <= budget * n_old && lost_new * 1000 <= budget * n_new, "page {i} at {dpi} dpi: unmatched {lost_old} of {n_old}, {lost_new} of {n_new}");
                assert!(n_new * 1000 <= 1020 * n_old && n_old * 1000 <= 1020 * n_new, "page {i}: ink {n_old} vs {n_new}");
            }
        }
    }

    /// Screen painting is unchanged: the raster target (the switch off) is today's page pixel for pixel, whatever a
    /// vector page was made before it on the same thread (the switch is scoped).
    #[test]
    fn the_switch_is_scoped_and_the_raster_pages_are_untouched() {
        let fonts = egui::FontDefinitions::default();
        let mut app = scene_app(1700.0);
        let setup = PageSetup::default();
        let job = app.print_job(0, Device::sheet(&setup, 110.0), setup);
        assert!(!scene::vector());
        let _ = app.page_scene(&fonts, &job, 0, true, Target::Vector);
        assert!(!scene::vector(), "page_scene leaves the mode as it found it");
        for i in 0..job.pages.len() {
            let old = app.legacy_render_page(&fonts, &job, i, true);
            assert_eq!(differing(&old, &app.render_page(&fonts, &job, i, true)), 0, "page {i}");
        }
    }

    /// The view `app` draws on a `screen` at the system `dpi` and channel-area `zoom` (leaves both set; the caller
    /// resets them).
    fn drawn(dpi: u32, zoom: f32, screen: Vec2) -> App {
        drawn_at(dpi, zoom, screen, None)
    }

    fn drawn_at(dpi: u32, zoom: f32, screen: Vec2, xscale: Option<f64>) -> App {
        crate::dpi::set(dpi);
        let mut app = App::new();
        app.set_area_zoom(zoom);
        app.dispatch(Command::Demo);
        if xscale.is_some() {
            app.docs[0].xscale = xscale;
        }
        app.active_doc_mut().unwrap().show_grid = true;
        let ctx = egui::Context::default();
        ctx.set_fonts(crate::app_fonts());
        for k in 0..3 {
            let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, screen)), time: Some(0.05 * (k + 1) as f64), ..Default::default() };
            let _ = ctx.run(raw, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| app.lanes_ui(ui));
            });
        }
        app
    }

    /// A printed page does not depend on the display scaling or the channel-area scale: with the view drawn at
    /// 100 % / 165 % and zoom 1 / 2 (the lanes growing until the vertical bar appears on screen) the plan and
    /// every painted shape of the page are the same (design Constraints, §3.4).
    #[test]
    fn a_channel_page_is_identical_at_every_display_and_channel_area_scale() {
        // A view that has no vertical bar at 100 % and needs one at zoom 2.
        let screen = {
            crate::dpi::set(96);
            let probe = drawn(96, 1.0, Vec2::new(1200.0, 2000.0));
            let rows = lanes::lane_layout(&probe.docs[0]);
            let band = g::ruler_h() + g::diff_band_h();
            Vec2::new(1200.0, rows.iter().map(|r| r.h).sum::<f32>() + band + 2.0 + 16.0 + 16.0 + 30.0)
        };
        // A fresh view (its default time scale: the 100 % fit at every scale) and one with a pinned scale.
        for pin in [None, Some(0.5)] {
        let page = |dpi: u32, zoom: f32| {
            let app = drawn_at(dpi, zoom, screen, pin);
            let setup = PageSetup { at_100: true, ..PageSetup::default() };
            let dev = Device::sheet(&setup, 110.0);
            let bar = app.geo.view_rects.is_some_and(|(full, plot)| plot.right() < full.right());
            let plan = app.osc_plan(0, &dev, &setup);
            let ctx = egui::Context::default();
            ctx.set_fonts(crate::app_fonts());
            let out = ctx.run(egui::RawInput::default(), |ctx| app.paint_osc_slice(ctx, 0, &plan, 0, 0.0));
            let shapes = format!("{:?}", out.shapes);
            crate::dpi::set_zoom(1.0);
            crate::dpi::set(96);
            (format!("{plan:?}"), shapes, bar)
        };
        let base = page(96, 1.0);
        assert!(!base.2, "no bar at 100 %");
        for (dpi, zoom) in [(158, 1.0), (96, 2.0), (158, 2.0), (192, 1.5)] {
            let got = page(dpi, zoom);
            if zoom >= 2.0 {
                assert!(got.2, "the lanes grew: the view shows its bar at {dpi} dpi, zoom {zoom}");
            }
            assert_eq!(got.0, base.0, "the plan at {dpi} dpi, zoom {zoom}");
            assert!(got.1 == base.1, "the page's shapes at {dpi} dpi, zoom {zoom}, time scale {pin:?}");
        }
        }
    }

    /// The curves, the sample marks and the discrete bars of a printed page do not depend on the display scale or the
    /// channel-area scale (unit D): a record at 25 px a sample (marks, bars with their run ends and the data-end stub)
    /// and one zoomed out (columns of samples, transition ticks) give the same page at every scale.
    #[test]
    fn the_curves_marks_and_bars_of_a_page_are_identical_at_every_scale() {
        let screen = Vec2::new(1200.0, 1500.0);
        for xscale in [1.0, 0.01] {
            let page = |dpi: u32, zoom: f32| {
                let mut app = drawn_at(dpi, zoom, screen, Some(xscale));
                // The page starts just before the first transition of a discrete channel.
                let d = &app.docs[0];
                let at = (0..d.osc.digital.len()).find_map(|i| (1..d.osc.sample_count()).find(|&k| d.dig_on(i, k) != d.dig_on(i, k - 1))).unwrap_or(2);
                app.docs[0].first = at.saturating_sub(2);
                let setup = PageSetup { at_100: true, ..PageSetup::default() };
                let dev = Device::sheet(&setup, 110.0);
                let plan = app.osc_plan(0, &dev, &setup);
                let ctx = egui::Context::default();
                ctx.set_fonts(crate::app_fonts());
                let out = ctx.run(egui::RawInput::default(), |ctx| app.paint_osc_slice(ctx, 0, &plan, 0, 0.0));
                crate::dpi::set_zoom(1.0);
                crate::dpi::set(96);
                out.shapes
            };
            let base = page(96, 1.0);
            // The page really has what the test is about.
            let meshes: Vec<&egui::epaint::Mesh> = base.iter().filter_map(|c| match &c.shape { egui::Shape::Mesh(m) => Some(m), _ => None }).collect();
            assert!(meshes.len() >= 3, "xscale {xscale}: the curves are on the page");
            let with_marks = meshes.iter().filter(|m| m.vertices.len() == 12 && m.calc_bounds().size() == Vec2::splat(3.0)).count();
            assert_eq!(with_marks > 0, xscale == 1.0, "xscale {xscale}: sample marks (dots of 3 x 3) only while zoomed in");
            let bar_h = 2.0 * 6.0;
            let bars: Vec<f32> = base.iter().filter_map(|c| match &c.shape { egui::Shape::Rect(r) if (r.rect.height() - bar_h).abs() < 0.01 => Some(r.rect.width()), _ => None }).collect();
            assert!(!bars.is_empty(), "xscale {xscale}: discrete bars on the page");
            if xscale == 1.0 {
                assert!(bars.iter().any(|w| (w - 1.0) % 25.0 == 0.0), "a run end of one pixel: {bars:?}");
            } else {
                assert!(bars.contains(&1.0), "a transition tick 1 px wide: {bars:?}");
            }
            let base = format!("{base:?}");
            for (dpi, zoom) in [(144, 1.0), (158, 1.0), (96, 2.0), (158, 2.0), (192, 1.5)] {
                assert!(format!("{:?}", page(dpi, zoom)) == base, "xscale {xscale}: the page's shapes at {dpi} dpi, zoom {zoom}");
            }
        }
    }

    /// The plan does not depend on either window scroll bar of the screen: a view that shows both bars (the record
    /// does not fit at scale 1; the lanes taller than the window), with the window's height inside the bar-thickness
    /// window (the horizontal bar's 16 / 25 / 27 px decide the vertical one), at every display and channel-area scale.
    #[test]
    fn the_plan_does_not_depend_on_either_screen_bar() {
        // The window's height `extra` px above the lanes + ruler + 2 (the CentralPanel's margins, 16, come on top):
        // 4 puts a 100 % view's vertical bar in (the horizontal bar's 16 px push the lanes out), 20 leaves it out
        // while the screen's thicker horizontal bar (25 / 27 px at 150 / 165 %) would put it in.
        for extra in [4.0, 20.0] {
            let screen = {
                crate::dpi::set(96);
                let probe = drawn_at(96, 1.0, Vec2::new(1200.0, 2000.0), Some(1.0));
                let rows = lanes::lane_layout(&probe.docs[0]);
                let band = g::ruler_h() + g::diff_band_h();
                Vec2::new(1200.0, rows.iter().map(|r| r.h).sum::<f32>() + band + 2.0 + extra + 16.0)
            };
            let plan = |dpi: u32, zoom: f32| {
                let app = drawn_at(dpi, zoom, screen, Some(1.0));
                let (full, plot) = app.geo.view_rects.expect("drawn");
                let hbar = plot.bottom() < full.bottom();
                let setup = PageSetup { at_100: true, ..PageSetup::default() };
                let dev = Device::sheet(&setup, 110.0);
                let plan = app.osc_plan(0, &dev, &setup);
                crate::dpi::set_zoom(1.0);
                crate::dpi::set(96);
                (format!("{plan:?}"), hbar)
            };
            let base = plan(96, 1.0);
            for dpi in [96, 144, 158] {
                for zoom in [1.0, 2.0] {
                    let got = plan(dpi, zoom);
                    assert!(got.1, "the record does not fit at scale 1: the horizontal bar is on at {dpi} dpi, zoom {zoom}");
                    assert_eq!(got.0, base.0, "extra {extra}: the plan at {dpi} dpi, zoom {zoom}");
                }
            }
        }
    }

    /// Copy's picture of the view is what the screen shows (display scale and item 35 included): at zoom 2 the first
    /// lane's separator lies twice as far down.
    #[test]
    fn the_copy_picture_follows_the_screen() {
        let sep_rows = |zoom: f32| {
            let mut app = drawn(96, zoom, Vec2::new(1200.0, 900.0));
            let pic = app.view_picture().expect("the view was drawn");
            let h0 = lanes::lane_layout(&app.docs[0])[0].h;
            crate::dpi::set_zoom(1.0);
            // Plot column well right of the panel: the LANE_BORDER-coloured rows are the lane separators.
            let x = pic.w - 40;
            let line = crate::theme::LANE_BORDER;
            // The raster rounds a non-grey colour by one step at times (125 / 126 for 0x7D).
            let near = |p: [u8; 3]| p.iter().zip([line.r(), line.g(), line.b()]).all(|(&a, b)| a.abs_diff(b) <= 1);
            let rows: Vec<usize> = (0..pic.h).filter(|&y| near(pic.px[y * pic.w + x])).collect();
            (rows, h0)
        };
        let (a, h_a) = sep_rows(1.0);
        let (b, h_b) = sep_rows(2.0);
        assert_eq!(a[0] as f32, h_a - 1.0, "the first separator ends the first lane");
        assert_eq!(h_b, 2.0 * h_a, "the lanes are twice as tall");
        assert_eq!(b[0] as f32, h_b - 2.0, "the picture shows the doubled lane with a 2 px separator");
    }

    /// Round 3 / 4 (#454): where a lane border crosses a grey grid line, the pixel is the border's colour on screen (the
    /// view's picture): the border lies on top; the divider is the border's colour too, so its crossing is that colour
    /// whatever the order. On paper the paint order is checked.
    #[test]
    fn the_lane_border_is_on_top_where_it_crosses_the_grid() {
        let near = |p: [u8; 3], c: Color32| p.iter().zip([c.r(), c.g(), c.b()]).all(|(&a, b)| a.abs_diff(b) <= 1);
        let check = |w: usize, h: usize, px: &dyn Fn(usize, usize) -> [u8; 3], what: &str| {
            // The border rows: rows in the border's colour across most of the picture (a discrete bar and the text share
            // the colour but not the width); then every crossing along them.
            let rows: Vec<usize> = (1..h - 1).filter(|&y| (0..w).filter(|&x| near(px(x, y), crate::theme::LANE_BORDER)).count() * 10 >= w * 9).collect();
            assert!(!rows.is_empty(), "{what}: borders found");
            let mut crossings = 0;
            for &y in &rows {
                for x in 0..w {
                    // A vertical grey line through this row: grey above and below the border.
                    let grey = |c: Color32| near(px(x, y - 1), c) || near(px(x, y + 1), c);
                    if grey(crate::theme::GRID) || grey(crate::theme::LANE_BORDER) {
                        crossings += 1;
                        assert!(near(px(x, y), crate::theme::LANE_BORDER), "{what}: the border's colour at the crossing ({x}, {y}): {:?}", px(x, y));
                    }
                }
            }
            assert!(crossings >= rows.len() * 2, "{what}: crossings checked (the grid's and the divider's): {crossings}");
            // The divider is the border's colour, not grey: a column of it runs down between the borders.
            let y0 = rows[0] + 3;
            assert!((0..w).any(|x| near(px(x, y0), crate::theme::LANE_BORDER) && near(px(x, y0 + 1), crate::theme::LANE_BORDER)), "{what}: the divider in the border's colour");
        };
        for (dpi, zoom) in [(96, 1.0), (158, 1.0)] {
            let mut app = drawn(dpi, zoom, Vec2::new(1200.0, 900.0));
            let pic = app.view_picture().expect("the view was drawn");
            check(pic.w, pic.h, &|x, y| pic.px[y * pic.w + x], &format!("screen at {dpi} dpi"));
            crate::dpi::set_zoom(1.0);
        }
        // On paper the border lies between pixel rows at most zooms (a blend, not one colour): the paint order is
        // checked instead — every border after every grid line; the divider in the border's colour (both passes).
        crate::dpi::set(96);
        let mut app = demo_app();
        app.active_doc_mut().unwrap().show_grid = true;
        let setup = PageSetup::default();
        let job = app.print_job(0, Device::sheet(&setup, 96.0), setup);
        let ctx = egui::Context::default();
        ctx.set_fonts(crate::app_fonts());
        let out = ctx.run(egui::RawInput::default(), |ctx| app.paint_osc_slice(ctx, 0, &job.plan, 0, 0.0));
        let solid = eframe::epaint::ColorMode::Solid;
        let idx = |pred: &dyn Fn(&[Pos2; 2], Color32) -> bool| -> Vec<usize> {
            out.shapes.iter().enumerate().filter_map(|(i, s)| match &s.shape { egui::Shape::LineSegment { points, stroke } => [crate::theme::GRID, crate::theme::LINE, crate::theme::LANE_BORDER].into_iter().find(|&c| stroke.color == solid(c)).filter(|&c| pred(points, c)).map(|_| i), _ => None }).collect()
        };
        let grid = idx(&|p, c| c == crate::theme::GRID && p[0].x == p[1].x && p[0].y.min(p[1].y) <= 0.5);
        let divider = idx(&|p, c| c == crate::theme::LANE_BORDER && p[0].x == p[1].x && p[0].y.min(p[1].y) <= 0.5);
        let grey_divider = idx(&|p, c| c == crate::theme::LINE && p[0].x == p[1].x && p[0].y.min(p[1].y) <= 0.5);
        let long = idx(&|p, c| c == crate::theme::LANE_BORDER && p[0].y == p[1].y && p[1].x - p[0].x > 100.0);
        assert!(!grid.is_empty() && divider.len() == 2 && grey_divider.is_empty() && !long.is_empty(), "{} {} {} {}", grid.len(), divider.len(), grey_divider.len(), long.len());
        assert!(long[0] > *grid.last().unwrap(), "paper: the borders after the grid");
        // Also at an area zoom of 1.65 (a two pixel rule): pages are laid out at the screen's area zoom unless at 100 %.
        for area in [1.0f32, 1.65] {
            app.set_area_zoom(area);
            // Every full-width horizontal separator on paper is black, the ruler's top line (and the band's edges) included,
            // each where the layout puts it, and where a lane ends right at one of them its border does not double it. A
            // one-page print, and a two-page one whose page-break ruler is drawn too.
            let pages_of = |setup: PageSetup| app_pages(&app, setup);
            let two = [PageSetup { at_100: area == 1.0, portrait: false, margins: [4000; 4] }, PageSetup { at_100: area == 1.0, ..PageSetup::default() }]
                .into_iter()
                .find(|&s| pages_of(s) >= 2)
                .expect("a setup that prints on two pages");
            for band in [false, true] {
                app.active_doc_mut().unwrap().diff_band = band;
                // Also a page exactly as tall as the lanes and the ruler (+ band): the last lane ends right at the rule.
                let mut tight = app.print_job(0, Device::sheet(&setup, 96.0), setup).plan;
                let band_h = g::ruler_h() + if band { g::diff_band_h() } else { 0.0 };
                tight.page_h = lanes::lane_layout_with(&app.docs[0], tight.lane_factors).iter().map(|r| r.h).sum::<f32>() + band_h;
                tight.pages = 1;
                let plans = [(app.print_job(0, Device::sheet(&setup, 96.0), setup).plan, 1), (app.print_job(0, Device::sheet(&two, 96.0), two).plan, 2), (tight, 1)];
                for (plan, want_pages) in plans {
                    assert!(plan.pages >= want_pages, "{} pages", plan.pages);
                    let lw = crate::dpi::with_dpi_zoom(96, plan.zoom, g::line_w);
                    for slice in 0..plan.pages {
                        let out = ctx.run(egui::RawInput::default(), |ctx| app.paint_osc_slice(ctx, 0, &plan, slice, 0.0));
                        let full = |c: Color32| -> Vec<f32> { out.shapes.iter().filter_map(|s| match &s.shape { egui::Shape::LineSegment { points, stroke } if stroke.color == solid(c) && points[0].y == points[1].y && points[1].x - points[0].x > 100.0 => Some(points[0].y), _ => None }).collect() };
                        let lanes = lanes::lane_layout_with(&app.docs[0], plan.lane_factors).len();
                        assert!(full(crate::theme::LINE).is_empty(), "paper, band {band}, {} pages: no full-width line is left grey", plan.pages);
                        let mut black = full(crate::theme::LANE_BORDER);
                        black.sort_by(f32::total_cmp);
                        // The lines are as many as the lanes + the rulers' top lines + the band's, less the borders a rule replaced.
                        assert!(black.len() <= lanes + plan.pages + usize::from(band), "paper, band {band}, {} pages: {black:?}", plan.pages);
                        // No two black lines touch (a doubled rule): every gap is wider than a rule.
                        assert!(black.windows(2).all(|w| w[1] - w[0] > lw + 0.75), "paper, band {band}, {} pages, slice {slice}: no doubled rule: {black:?}", plan.pages);
                        // Where the lines are: the last page's band top and ruler top; each earlier page's break ruler's top.
                        let page = plan.page_h;
                        let total = plan.pages as f32 * page;
                        let dy = -(slice as f32) * page;
                        let rband = g::ruler_h() + if band { g::diff_band_h() } else { 0.0 };
                        // A one-pixel line is drawn on its row's centre.
                        let has = |y: f32| black.iter().filter(|&&b| b == y + if lw == 1.0 { 0.5 } else { 0.0 }).count();
                        let ruler_y = g::px_at(dy + total - g::ruler_h(), lw);
                        assert_eq!(has(ruler_y), 1, "paper, band {band}, {} pages, slice {slice}: the ruler's top line at dy + total - ruler_h ({ruler_y}), once: {black:?}", plan.pages);
                        if band {
                            let band_y = g::px_at(dy + total - rband, lw);
                            assert_eq!(has(band_y), 1, "paper, band {band}, {} pages, slice {slice}: the band's top line at dy + total - band ({band_y}), once: {black:?}", plan.pages);
                        }
                        if plan.pages > 1 {
                            let brk = g::px_at(dy + page - g::ruler_h(), lw);
                            assert_eq!(has(brk), 1, "paper, band {band}, slice {slice}: the page-break ruler's top line ({brk}), once: {black:?}");
                        }
                    }
                }
            }
        }
        app.set_area_zoom(1.0);
    }

    /// #510: on a printed page the difference band's arrow and number lie in the band, clear of its top line and of the
    /// marks' labels, at every channel-area scale and under «Print at 100 %», whatever the screen's display scale.
    #[test]
    fn a_printed_band_holds_its_arrow_and_number() {
        use crate::lanes::band_tests::{app_with_visors, read_band};
        let mut app = app_with_visors();
        let ctx = egui::Context::default();
        ctx.set_fonts(crate::app_fonts());
        for (dpi, percent, at_100) in App::AREA_SCALES.iter().flat_map(|&p| [(96, p, false), (158, p, false), (158, p, true)]) {
            crate::dpi::set(dpi);
            app.set_area_zoom(f32::from(percent) / 100.0);
            let setup = PageSetup { at_100, ..PageSetup::default() };
            // A page wide enough for the visors at every scale: only the band's rows are looked at.
            let plan = OscPlan { client_w: 4000.0, ..app.print_job(0, Device::sheet(&setup, 96.0), setup).plan };
            let slice = plan.pages - 1;
            let out = ctx.run(egui::RawInput::default(), |ctx| app.paint_osc_slice(ctx, 0, &plan, slice, 0.0));
            let band = crate::dpi::with_dpi_zoom(96, plan.zoom, || {
                let left = crate::laneheader::panel_width_set(&app.docs[0], plan.client_w, plan.panel_w);
                let ruler_top = plan.page_h - g::ruler_h();
                Rect::from_min_max(Pos2::new(left, ruler_top - g::diff_band_h()), Pos2::new(plan.client_w, ruler_top))
            });
            if let Err(e) = read_band(&out.shapes, 1.0, band).check(&format!("{dpi} dpi, area {percent} %, print at 100 % {at_100}"), 1.0) {
                panic!("{e}");
            }
        }
        app.set_area_zoom(1.0);
        crate::dpi::set(96);
    }

    /// #357: an added time axis is printed as it is drawn; with the page break at it, its whole row goes to the next page.
    #[test]
    fn an_added_time_axis_at_a_page_break_goes_whole_to_the_next_page() {
        use crate::app::{ChanKey, TimeUnit};
        crate::dpi::set(96);
        let mut app = drawn(96, 1.0, Vec2::new(1200.0, 700.0));
        let d = &mut app.docs[0];
        d.selection = [ChanKey::Analog(1)].into();
        let id = d.add_axis("Axis", TimeUnit::Milli, crate::timeaxis::AxisZero::Start, true);
        let setup = PageSetup::default();
        let mut plan = app.print_job(0, Device::sheet(&setup, 96.0), setup).plan;
        let rows = lanes::lane_layout_with(&app.docs[0], plan.lane_factors);
        let at = rows.iter().position(|r| r.key == ChanKey::Axis(id)).unwrap();
        assert_eq!((at, rows[at].h), (2, 64.0));
        let above: f32 = rows[..at].iter().map(|r| r.h).sum();
        // Half the row would fit over the page's ruler.
        plan.page_h = above + 32.0 + lanes::band_h(&app.docs[0]);
        plan.pages = osc_page_count(&rows.iter().map(|r| r.h).collect::<Vec<_>>(), lanes::band_h(&app.docs[0]), plan.page_h);
        let ctx = egui::Context::default();
        let texts = |slice: usize| -> Vec<(String, f32)> {
            let out = ctx.run(egui::RawInput::default(), |ctx| app.paint_osc_slice(ctx, 0, &plan, slice, 0.0));
            out.shapes.iter().filter_map(|s| if let egui::Shape::Text(t) = &s.shape { Some((t.galley.text().to_owned(), t.pos.y)) } else { None }).collect()
        };
        let y = |slice: usize| texts(slice).into_iter().find(|t| t.0 == "Axis").expect("the name is drawn").1;
        assert!(y(0) > plan.page_h, "not on the first page");
        assert!((0.0..64.0).contains(&y(1)), "at the top of the second: {}", y(1));
        // Its values are there, over the page's own ruler.
        let zero = format!("0 {}", crate::i18n::tr("unit-ms"));
        assert!(texts(1).iter().any(|t| t.0 == zero && (30.0..64.0).contains(&t.1)));
    }

    /// #357: on the page too the «0» of a visor's axis stands beside the visor's line.
    #[test]
    fn the_printed_zero_of_a_visors_axis_stands_beside_the_visors_line() {
        crate::dpi::set(96);
        let mut app = drawn(96, 1.0, Vec2::new(1200.0, 700.0));
        let d = &mut app.docs[0];
        d.selection = [crate::app::ChanKey::Analog(0)].into();
        (d.xscale, d.aux_cursor, d.v_shown) = (Some(0.25), 40, [false, true, false]);
        d.add_axis("Axis", crate::app::TimeUnit::Milli, crate::timeaxis::AxisZero::Visor(1), true);
        let setup = PageSetup::default();
        let plan = app.print_job(0, Device::sheet(&setup, 96.0), setup).plan;
        let top = lanes::lane_layout_with(&app.docs[0], plan.lane_factors)[0].h;
        let out = egui::Context::default().run(egui::RawInput::default(), |ctx| app.paint_osc_slice(ctx, 0, &plan, 0, 0.0));
        let zero = format!("0 {}", crate::i18n::tr("unit-ms"));
        let label = out.shapes.iter().find_map(|c| if let egui::Shape::Text(t) = &c.shape { (t.galley.text() == zero && (top..top + 64.0).contains(&t.pos.y)).then(|| t.pos.x + t.galley.rect.left()) } else { None }).expect("the label");
        let line = out.shapes.iter().find_map(|c| match &c.shape {
            egui::Shape::LineSegment { points, stroke } if stroke.color == eframe::epaint::ColorMode::Solid(crate::theme::VISOR[1]) => Some(points[0].x),
            _ => None,
        }).expect("the line");
        assert!((1.0..8.0).contains(&(label - line)), "the line at {line}, the label from {label}");
    }

    /// The number of pages `setup` prints the channel area on.
    fn app_pages(app: &App, setup: PageSetup) -> usize {
        app.print_job(0, Device::sheet(&setup, 96.0), setup).plan.pages
    }

    /// #454 (round 2): under the last lane the border and the band's / ruler's top line touch; exactly one black rule of
    /// the lane-border thickness is drawn there, at the row the layout gives the line, on screen at 100 % and 165 %, the
    /// view pinned to the bottom (a short window) and not (a tall one), with and without the difference band.
    #[test]
    fn the_rule_under_the_last_lane_is_one_border_thick_where_the_layout_puts_it() {
        let near = |p: [u8; 3]| p.iter().zip([crate::theme::LANE_BORDER.r(), crate::theme::LANE_BORDER.g(), crate::theme::LANE_BORDER.b()]).all(|(&a, b)| a.abs_diff(b) <= 1);
        for (dpi, zoom) in [(96, 1.0), (96, 1.65), (158, 1.0)] {
            for (tall, height) in [(false, 500.0), (true, 2400.0)] {
                for band_shown in [false, true] {
                    let what = format!("{dpi} dpi, zoom {zoom}, {} view, band {band_shown}", if tall { "unpinned" } else { "pinned" });
                    let mut app = drawn(dpi, zoom, Vec2::new(1200.0, height));
                    app.active_doc_mut().unwrap().diff_band = band_shown;
                    let (lw, ruler_h) = (g::line_w(), g::ruler_h());
                    let band = g::ruler_h() + if band_shown { g::diff_band_h() } else { 0.0 };
                    let content_h: f32 = lanes::lane_layout(&app.docs[0]).iter().map(|r| r.h).sum();
                    let pic = app.view_picture().expect("the view was drawn");
                    crate::dpi::set_zoom(1.0);
                    let ruler_bottom = (content_h + band).min(pic.h as f32);
                    assert_eq!(tall, content_h + band < pic.h as f32, "{what}: the view is {}pinned", if tall { "un" } else { "" });
                    // The black full-width rows, as runs of whole rows.
                    let rows: Vec<usize> = (0..pic.h).filter(|&y| (0..pic.w).filter(|&x| near(pic.px[y * pic.w + x])).count() * 10 >= pic.w * 9).collect();
                    let mut runs: Vec<(usize, usize)> = Vec::new();
                    for &y in &rows {
                        match runs.last_mut() {
                            Some(r) if r.0 + r.1 == y => r.1 += 1,
                            _ => runs.push((y, 1)),
                        }
                    }
                    assert!(runs.iter().all(|r| r.1 == lw as usize), "{what}: every rule is {lw} thick: {runs:?}");
                    // Where the lines are: the ruler's top at `ruler_bottom - ruler_h`, the band's at `ruler_bottom - band`.
                    let top_row = |y: f32| (g::px_at(y, lw) - if lw == 1.0 { 0.0 } else { lw / 2.0 }) as usize;
                    let ruler_row = top_row(ruler_bottom - ruler_h);
                    let band_row = top_row(ruler_bottom - band);
                    assert!(runs.iter().any(|r| r.0 == ruler_row), "{what}: the ruler's top line at row {ruler_row}: {runs:?}");
                    assert!(runs.iter().any(|r| r.0 == band_row), "{what}: the rule under the last lane at row {band_row}: {runs:?}");
                    // One rule where the last lane ends: none of the lane borders touches it.
                    assert!(!runs.iter().any(|r| r.0 + r.1 > band_row.saturating_sub(lw as usize) && r.0 < band_row), "{what}: no border adjoins the rule: {runs:?}");
                    // Band: the band's top and the ruler's top are two rules; plain: one (they are the same row).
                    let n_at = |a: usize, b: usize| runs.iter().filter(|r| r.0 >= a && r.0 <= b).count();
                    assert_eq!(n_at(band_row, ruler_row), 1 + usize::from(band_shown), "{what}: the rules from the band's top to the ruler's top: {runs:?}");
                }
            }
        }
        crate::dpi::set(96);
    }

    /// The pixels of a colour in a picture `w` wide.
    struct Ink {
        w: usize,
        on: Vec<bool>,
    }

    /// The pictures of the demo record whose first channel is zoomed vertically (a window of ±200) and has `spikes`
    /// (sample, value): the screen, the raster page and the page of the smooth paths (the preview), each cut down to
    /// the channel's colour right of the stats panel (the panel's own numbers name the values).
    fn spiked(first_from_end: Option<usize>, spikes: &[(usize, f64)]) -> [Ink; 3] {
        let mut app = drawn(96, 1.0, Vec2::new(1200.0, 900.0));
        let d = app.active_doc_mut().unwrap();
        let len = d.osc.analog[0].samples.len();
        for &(k, v) in spikes {
            d.osc.analog[0].samples[k] = v;
        }
        d.recompute(false);
        d.chans[0].window = Some(g::Window { lo: -200.0, hi: 200.0, kind: 0 });
        d.first = first_from_end.map_or(0, |n| len - n);
        // The other channels out of the way: theirs may be the same colour.
        d.chans.iter_mut().skip(1).for_each(|c| c.visible = false);
        let c = d.chans[0].color;
        let want = [c.r(), c.g(), c.b()];
        let ink = |pic: Canvas, from: usize| Ink { w: pic.w, on: (0..pic.w * pic.h).map(|i| i % pic.w >= from && pic.px[i].iter().zip(want).all(|(&a, b)| a.abs_diff(b) < 60)).collect() };
        let screen = app.view_picture().expect("the view was drawn");
        let setup = PageSetup::default();
        let job = app.print_job(0, Device::sheet(&setup, 96.0), setup);
        let fonts = egui::FontDefinitions::default();
        let page = app.render_page(&fonts, &job, 0, false);
        let smooth = app.preview_sheet(&fonts, &job, 0, false, 96.0, 1).expect("a page");
        let (a, b, c) = (screen.w / 4, page.w / 3, smooth.w / 3);
        let out = [ink(screen, a), ink(page, b), ink(smooth, c)];
        crate::dpi::set(96);
        out
    }

    /// #526: a finite sample of 1e30 on a vertically zoomed channel is drawn as a merely large one (one whose rows
    /// still fit the integer arithmetic) on the screen and on both pages: up or down, on the first sample, the last,
    /// among ordinary ones, and two neighbours on opposite sides.
    #[test]
    fn an_absurd_spike_on_a_zoomed_channel_is_drawn_like_a_large_one() {
        let len = demo_app().docs[0].osc.analog[0].samples.len();
        for (what, from_end, at) in [("first and middle", None, vec![(0, 1.0), (10, -1.0), (11, -1.0)]), ("last", Some(20), vec![(len - 1, 1.0)]), ("opposite", None, vec![(10, 1.0), (11, -1.0)])] {
            for sign in [1.0, -1.0] {
                let with = |v: f64| spiked(from_end, &at.iter().map(|&(k, s)| (k, sign * s * v)).collect::<Vec<_>>());
                let (large, absurd) = (with(1e8), with(1e30));
                for (i, where_) in ["screen", "page", "smooth page"].iter().enumerate() {
                    let (a, b) = (&large[i], &absurd[i]);
                    assert!(a.on.iter().any(|&b| b), "{what} {sign} {where_}: the curve shows");
                    if what != "opposite" {
                        let differ = a.on.iter().zip(&b.on).filter(|(a, b)| a != b).count();
                        assert_eq!(differ, 0, "{what} {sign} {where_}: pixels differ");
                    } else {
                        // Between 1e30 and -1e30 the straight line passes the whole lane at the very middle between the
                        // two samples: which of the two columns takes it is a tie. The same rows, a column apart at most.
                        for (from, to) in [(a, b), (b, a)] {
                            let lost = (0..from.on.len()).filter(|&p| from.on[p] && !(p.saturating_sub(2)..=(p + 2).min(to.on.len() - 1)).any(|q| q / to.w == p / from.w && to.on[q])).count();
                            assert_eq!(lost, 0, "{what} {sign} {where_}: ink with none beside it");
                        }
                    }
                }
            }
        }
    }

    /// #627: the pages have the rows of a mixed view in its order, each whole on one page: the page breaks fall between a
    /// lane and a discrete row either way round.
    #[test]
    fn a_mixed_view_is_printed_in_its_order() {
        use crate::app::ChanKey::{Analog, Digital};
        let mut app = drawn(96, 1.0, Vec2::new(1200.0, 900.0));
        let d = app.active_doc_mut().unwrap();
        while d.osc.digital.len() < 3 {
            let mut c = d.osc.digital[0].clone();
            c.id = format!("D{}", d.osc.digital.len() + 1);
            d.osc.digital.push(c);
            d.digital_visible.push(true);
        }
        assert!(d.move_lanes(&[Digital(2), Digital(0)], 1) && d.move_lanes(&[Analog(1)], 9) && d.move_lanes(&[Digital(1)], 5));
        let names: Vec<String> = lanes::lane_layout(d).iter().map(|r| crate::chandlg::row_name(d, r.key)).collect();
        let kinds: Vec<bool> = lanes::lane_layout(d).iter().map(|r| matches!(r.key, Digital(_))).collect();
        assert_eq!(kinds, [false, true, true, false, false, true, false, false, false]);
        let ctx = egui::Context::default();
        ctx.set_fonts(crate::app_fonts());
        let base = app.print_job(0, Device::sheet(&PageSetup::default(), 96.0), PageSetup::default()).plan;
        let rows = lanes::lane_layout_with(&app.docs[0], base.lane_factors);
        let band = lanes::band_h(&app.docs[0]);
        // Pages that end below each row but the last.
        for last in 0..rows.len() - 1 {
            let page_h = rows[..=last].iter().map(|r| r.h).sum::<f32>() + band + 1.0;
            if rows.iter().any(|r| r.h > page_h - band - 1.0) {
                continue;
            }
            let heights: Vec<f32> = rows.iter().map(|r| r.h).collect();
            let plan = OscPlan { page_h, pages: osc_page_count(&heights, band, page_h), ..base };
            assert!(plan.pages > 1);
            let mut printed: Vec<(usize, f32, String)> = Vec::new();
            for slice in 0..plan.pages {
                let out = ctx.run(egui::RawInput::default(), |ctx| app.paint_osc_slice(ctx, 0, &plan, slice, 0.0));
                printed.extend(out.shapes.iter().filter_map(|s| match &s.shape {
                    egui::Shape::Text(t) if names.iter().any(|n| n == t.galley.text()) && (0.0..page_h).contains(&t.pos.y) => Some((slice, t.pos.y, t.galley.text().to_string())),
                    _ => None,
                }));
            }
            printed.sort_by(|a, b| (a.0, a.1).partial_cmp(&(b.0, b.1)).unwrap());
            assert_eq!(printed.iter().map(|p| p.2.clone()).collect::<Vec<_>>(), names, "a page ends below row {last}");
            assert_eq!(printed.iter().filter(|p| p.0 == 0).count(), last + 1, "a page ends below row {last}");
        }
    }

    /// #509: with the difference band shown, a printed horizontal visor ends at the band's top, as on screen: the line
    /// of a value that would fall into the band is left out and its label stands on the band's top. Without the band
    /// that edge is where the vertical visors end too.
    #[test]
    fn a_printed_horizontal_visor_ends_at_the_band() {
        let mut app = drawn(96, 1.0, Vec2::new(1200.0, 900.0));
        let ctx = egui::Context::default();
        ctx.set_fonts(crate::app_fonts());
        let red = crate::theme::VISOR[0];
        let solid = egui::epaint::ColorMode::Solid(red);
        // Analog lanes only: a visor sits on no other.
        app.active_doc_mut().unwrap().digital_visible.iter_mut().for_each(|v| *v = false);
        for band in [true, false] {
            app.active_doc_mut().unwrap().diff_band = band;
            let setup = PageSetup::default();
            let mut plan = app.print_job(0, Device::sheet(&setup, 96.0), setup).plan;
            // A page the lanes and the bottom band fill exactly: the last lane ends on the band's top.
            let rows = lanes::lane_layout_with(&app.docs[0], plan.lane_factors);
            let lanes_h: f32 = rows.iter().map(|r| r.h).sum();
            plan.page_h = lanes_h + g::ruler_h() + if band { g::diff_band_h() } else { 0.0 };
            plan.pages = 1;
            // ГВ1 on the last analog lane, 6 px under the lanes' end: in the band's (the ruler's) top rows.
            let (li, last) = rows.iter().enumerate().rfind(|(_, r)| matches!(r.key, crate::app::ChanKey::Analog(_))).unwrap();
            assert_eq!(li, rows.len() - 1, "an analog lane is the last one");
            let top: f32 = rows[..li].iter().map(|r| r.h).sum();
            let (lo, hi) = lanes::row_range(&app.docs[0], last);
            let value = g::y_value(lanes_h + 6.0, top, last.h, lo, hi);
            app.active_doc_mut().unwrap().hviz[0] = crate::app::HVizir { shown: true, chan: Some(last.key), value };
            let out = ctx.run(egui::RawInput::default(), |ctx| app.paint_osc_slice(ctx, 0, &plan, 0, 0.0));
            let lines = out.shapes.iter().filter(|s| matches!(&s.shape, egui::Shape::LineSegment { points, stroke } if stroke.color == solid && points[0].y == points[1].y)).count();
            let label = out.shapes.iter().find_map(|s| match &s.shape { egui::Shape::Text(t) if t.galley.job.sections.first().is_some_and(|f| f.format.color == red) && t.galley.text() == crate::i18n::tr("visor-h1") => Some(t.pos.y + t.galley.size().y), _ => None });
            assert_eq!(lines, 0, "band {band}: no line in the band or on the ruler");
            assert_eq!(label.map(f32::round), Some(lanes_h.round()), "band {band}: the label stands on the lanes' end");
        }
    }

    /// The first page of the drawn view `app` as a printed channel page at `setup` (the plan and the shapes), and the
    /// thread's scales restored.
    fn osc_page(app: &App, setup: PageSetup) -> (OscPlan, String) {
        let dev = Device::sheet(&setup, 110.0);
        let plan = app.osc_plan(0, &dev, &setup);
        let ctx = egui::Context::default();
        ctx.set_fonts(crate::app_fonts());
        let out = ctx.run(egui::RawInput::default(), |ctx| app.paint_osc_slice(ctx, 0, &plan, 0, 0.0));
        (plan, format!("{:?}", out.shapes))
    }

    /// «Print at 100 %» off (#395): the page follows the channel-area scale of the screen (text and lanes 1.5 times
    /// larger at 150 %, 1 / 1.5 of the span on a page) and never the display scale (the same page at 96 and 158 dpi).
    #[test]
    fn a_page_follows_the_channel_area_scale_unless_printed_at_100() {
        let screen = Vec2::new(1200.0, 1500.0);
        let off = PageSetup::default();
        let on = PageSetup { at_100: true, ..PageSetup::default() };
        let at = |dpi: u32, zoom: f32, setup: PageSetup| {
            let app = drawn_at(dpi, zoom, screen, Some(1.0));
            let page = osc_page(&app, setup);
            crate::dpi::set_zoom(1.0);
            crate::dpi::set(96);
            page
        };
        let (plan100, base) = at(96, 1.0, off);
        assert_eq!((plan100.zoom, plan100.panel_w, plan100.lane_factors), (1.0, None, true));
        let (plan150, p150) = at(96, 1.5, off);
        assert_eq!(plan150.zoom, 1.5, "the plan holds the screen's channel-area scale");
        assert!(p150 != base, "a page at item 35 = 150 % differs from 100 %");
        // Text, lanes and the time scale are 1.5 times larger; the same width holds fewer samples.
        crate::dpi::with_dpi_zoom(96, plan150.zoom, || {
            assert_eq!((crate::oscgeom::px_per_sample(), crate::oscgeom::ruler_h(), crate::dpi::zfont(10.0)), (37.5, 45.0, 15.0));
        });
        assert_eq!(plan150.client_w, plan100.client_w, "the page is as wide as the view, so it spans 1 / 1.5 of the samples");
        // The display scale does not count.
        for dpi in [144, 158, 192] {
            let (plan, got) = at(dpi, 1.5, off);
            assert_eq!(format!("{plan:?}"), format!("{plan150:?}"), "the plan at {dpi} dpi");
            assert!(got == p150, "the page at {dpi} dpi, item 35 = 150 %");
        }
        // Printed at 100 %: the same page whatever item 35 is.
        let (plan_on, p_on) = at(96, 1.5, on);
        assert_eq!(plan_on.zoom, 1.0);
        let (_, p_on_100) = at(96, 1.0, on);
        assert!(p_on == p_on_100, "«Print at 100 %»: item 35 = 150 % prints the 100 % page");
        assert!(p_on != p150);
    }

    /// The panel width and a lane height the user dragged reach the page unless it is printed at 100 %.
    #[test]
    fn a_dragged_panel_width_and_lane_height_reach_the_page_unless_printed_at_100() {
        let screen = Vec2::new(1200.0, 1500.0);
        let off = PageSetup { portrait: false, ..PageSetup::default() };
        let on = PageSetup { at_100: true, ..PageSetup::default() };
        let at = |panel: Option<f32>, factor: Option<f32>, setup: PageSetup| {
            let mut app = drawn_at(96, 1.0, screen, Some(1.0));
            app.docs[0].panel_w = panel;
            app.docs[0].set_height_factor(crate::app::ChanKey::Analog(0), factor);
            osc_page(&app, setup)
        };
        let auto = {
            let probe = drawn_at(96, 1.0, screen, Some(1.0));
            crate::laneheader::panel_width(&probe.docs[0])
        };
        let (plain_plan, plain) = at(None, None, off);
        let (wide_plan, wide) = at(Some(auto + 60.0), None, off);
        let (tall_plan, tall) = at(None, Some(4.0), off);
        assert_eq!(wide_plan.panel_w, Some(auto + 60.0));
        assert!(wide != plain, "the dragged panel width is on the page");
        assert!(tall != plain && tall_plan.pages > plain_plan.pages, "the dragged lane height is on the page and takes more pages: {} / {}", tall_plan.pages, plain_plan.pages);
        let (_, wide_on) = at(Some(auto + 60.0), None, on);
        let (_, tall_on) = at(None, Some(4.0), on);
        let (plan_on, plain_on) = at(None, None, on);
        assert_eq!((plan_on.panel_w, plan_on.lane_factors), (None, false));
        assert!(wide_on == plain_on, "printed at 100 %: the automatic panel width");
        assert!(tall_on == plain_on, "printed at 100 %: the lanes' default heights");
    }

    /// «Print at 100 %» is kept with the other print settings: stored beside the margins, off for a settings file
    /// without it.
    #[test]
    fn print_at_100_is_kept_with_the_print_settings() {
        let mut v = std::collections::HashMap::new();
        assert!(!PageSetup::load(&v).at_100, "an old settings file loads with it off");
        v.insert("Print Parameters/Left Margin".to_string(), "1500".to_string());
        assert!(!PageSetup::load(&v).at_100);
        let mut s = PageSetup::load(&v);
        s.at_100 = true;
        s.store(&mut v);
        assert_eq!(v.get("Print Parameters/Print At 100").map(String::as_str), Some("1"));
        let back = PageSetup::load(&v);
        assert!(back.at_100 && back.margins[0] == 1500, "it survives a save and a reload");
        s.at_100 = false;
        s.store(&mut v);
        assert!(!PageSetup::load(&v).at_100);
        // Through the program: the setter keeps it in the store the next start loads.
        let mut app = App::new();
        app.persist = false;
        app.set_print_at_100(true);
        assert!(app.print.setup.at_100 && PageSetup::load(&app.store.view).at_100);
        // The margins the page setup returns keep it.
        let old = PageSetup { at_100: true, ..PageSetup::default() };
        assert!(printmath::setup_from_result(&old, [1000; 4], None, (210.0, 297.0)).at_100);
    }

    /// A lane taller than a page (item 35 = 200 %, landscape, a lane dragged to five times the height) is cut to what
    /// one page holds beside its ruler: it starts on page 1, the next lane starts below its end and on a page, and no
    /// lane overruns the one after it.
    #[test]
    fn a_lane_taller_than_a_page_is_cut_to_one_page() {
        let off = PageSetup { portrait: false, ..PageSetup::default() };
        let mut app = drawn_at(96, 2.0, Vec2::new(1200.0, 900.0), Some(1.0));
        app.docs[0].set_height_factor(crate::app::ChanKey::Analog(0), Some(5.0));
        let dev = Device::sheet(&off, 110.0);
        let plan = app.osc_plan(0, &dev, &off);
        let band = crate::dpi::with_dpi_zoom(96, plan.zoom, || g::ruler_h() + if app.docs[0].diff_band { g::diff_band_h() } else { 0.0 });
        let tall = crate::dpi::with_dpi_zoom(96, plan.zoom, || lanes::lane_layout_with(&app.docs[0], true)[0].h);
        let cap = plan.page_h - band - 1.0;
        assert!(tall > cap, "the lane is taller than a page: {tall} against {cap}");
        let ctx = egui::Context::default();
        ctx.set_fonts(crate::app_fonts());
        let out = ctx.run(egui::RawInput::default(), |ctx| app.paint_osc_slice(ctx, 0, &plan, 0, 0.0));
        // The lane separators (full-width LANE_BORDER hairlines) of the whole stacked image, top to bottom.
        let mut seps: Vec<f32> = out.shapes.iter().filter_map(|s| match &s.shape {
            egui::Shape::LineSegment { points, stroke } if stroke.color == eframe::epaint::ColorMode::Solid(crate::theme::LANE_BORDER) && points[0].y == points[1].y && points[0].x == 0.0 && points[1].x == plan.client_w => Some(points[0].y),
            _ => None,
        }).collect();
        seps.dedup();
        let total = plan.pages as f32 * plan.page_h;
        let (paged, hs) = {
            let mut rows = crate::dpi::with_dpi_zoom(96, plan.zoom, || lanes::lane_layout_with(&app.docs[0], true));
            cap_lanes(&mut rows, band, plan.page_h);
            let hs: Vec<f32> = rows.iter().map(|r| r.h).collect();
            (paged_tops(&hs, band, plan.page_h), hs)
        };
        assert_eq!((paged.tops[0], hs[0]), (0.0, cap), "page 1 holds the first lane, cut to the page");
        assert_eq!(plan.pages, osc_page_count(&hs, band, plan.page_h), "the plan counts the cut lanes");
        for i in 0..hs.len() {
            // The lane lies on a page and the painted image has its separator where the capped layout puts it.
            assert!(paged.tops[i] + hs[i] <= total, "lane {i} lies on a page");
            assert!(seps.contains(&(paged.tops[i] + hs[i] - 1.0)), "the painted separator of lane {i}: {seps:?}");
            if i > 0 {
                assert!(paged.tops[i] >= paged.tops[i - 1] + hs[i - 1] - 1.0, "lane {i} starts at or below the end of lane {}", i - 1);
            }
        }
        // Printed at 100 % the same view needs no cut.
        let on = PageSetup { at_100: true, ..off };
        assert!(app.osc_plan(0, &Device::sheet(&on, 110.0), &on).pages <= plan.pages);
    }

    /// The diagram pages are the same with «Print at 100 %» on and off at item 35 = 150 %.
    #[test]
    fn the_diagram_pages_do_not_follow_the_channel_area_scale() {
        let mut app = drawn_at(96, 1.5, Vec2::new(1200.0, 900.0), Some(1.0));
        app.docs[0].print_ticks = [false, true, true, true, true];
        let fonts = crate::app_fonts();
        let page = |app: &mut App, at_100: bool| {
            let setup = PageSetup { at_100, ..PageSetup::default() };
            let job = app.print_job(0, Device::sheet(&setup, 110.0), setup);
            assert_eq!(job.pages.len(), 4, "the four diagrams");
            (0..4).map(|i| app.render_page(&fonts, &job, i, true)).collect::<Vec<_>>()
        };
        let off = page(&mut app, false);
        let on = page(&mut app, true);
        for (i, (a, b)) in off.iter().zip(&on).enumerate() {
            assert_eq!(differing(a, b), 0, "diagram page {i}");
        }
    }

    /// #370: a diagram page does not depend on the display scale. Each of the four diagram pages, with its pane shown on
    /// screen as wide as the screen's scale makes it, prints the same at 100 %, 125 % and 165 % on a printer that gives
    /// scale 1 (110 dpi) and one that gives scale 2 (200 dpi).
    #[test]
    fn a_diagram_page_is_identical_at_every_display_scale() {
        let fonts = crate::app_fonts();
        let pages = |dpi: u32, printer: f32| {
            let mut app = drawn_at(dpi, 1.0, Vec2::new(1200.0, 900.0), Some(1.0));
            app.docs[0].print_ticks = [false, true, true, true, true];
            // The panes as the screen lays them out: 100 % lengths at the display scale.
            let k = dpi as f32 / 96.0;
            for pane in [PaneId::FREQUENCY, PaneId::VECTOR, PaneId::CIRCLE, PaneId::DIFFERENTIAL] {
                app.geo.pane_canvas.push((pane, Rect::from_min_size(Pos2::ZERO, Vec2::new(600.0, 400.0) * k)));
            }
            let setup = PageSetup::default();
            let job = app.print_job(0, Device::sheet(&setup, printer), setup);
            assert_eq!(job.pages.len(), 4, "the four diagrams");
            let out: Vec<Canvas> = (0..4).map(|i| app.render_page(&fonts, &job, i, false)).collect();
            crate::dpi::set(96);
            out
        };
        for printer in [110.0, 200.0] {
            let base = pages(96, printer);
            for dpi in [120, 158] {
                for (i, (a, b)) in base.iter().zip(&pages(dpi, printer)).enumerate() {
                    assert_eq!(differing(a, b), 0, "diagram page {i} at {dpi} dpi on a {printer} dpi printer");
                }
            }
        }
    }

    /// The box off: the plan still does not depend on either screen bar or on the display scale at item 35 = 200 %.
    #[test]
    fn the_plan_follows_neither_screen_bar_nor_display_scale_with_the_box_off() {
        let screen = {
            crate::dpi::set(96);
            let probe = drawn_at(96, 2.0, Vec2::new(1200.0, 2000.0), Some(1.0));
            let rows = lanes::lane_layout(&probe.docs[0]);
            let band = g::ruler_h() + g::diff_band_h();
            Vec2::new(1200.0, rows.iter().map(|r| r.h).sum::<f32>() + band + 2.0 + 20.0 + 16.0)
        };
        let plan = |dpi: u32| {
            let app = drawn_at(dpi, 2.0, screen, Some(1.0));
            let (full, plot) = app.geo.view_rects.expect("drawn");
            let hbar = plot.bottom() < full.bottom();
            let setup = PageSetup::default();
            let plan = app.osc_plan(0, &Device::sheet(&setup, 110.0), &setup);
            crate::dpi::set_zoom(1.0);
            crate::dpi::set(96);
            (format!("{plan:?}"), hbar)
        };
        let base = plan(96);
        assert!(base.1, "the record does not fit at scale 1: the horizontal bar is on");
        for dpi in [120, 144, 158] {
            assert_eq!(plan(dpi).0, base.0, "the plan at {dpi} dpi");
        }
    }
}
