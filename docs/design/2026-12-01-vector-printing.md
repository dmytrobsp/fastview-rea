# Vector printing through the system print window (#263)

Status: **approved by the maintainer on 2026-12-02** (with answers 7 and 8 below). Drafted 2026-12-01; consolidated 2026-12-02 after the user's answers
1–6; revised 2026-12-02 after the fresh builder's read and the controller's rulings (a)–(d); updated 2026-12-02 after the
U1 spike (go), the user's answer 6′ and U2's accepted deviations. Milestone 0.7.3. One
design: the earlier PrintDlgEx / GDI draft is superseded (see "History of decisions").

## Intent (the maintainer's words, 2026-11-30 / 2026-12-01, with the answers of 2026-12-01)

- "Make the print vector, instead of one bitmap per page." Pages go to the printer as vector drawing (lines,
  polygons, text), so a PDF made by «Microsoft Print to PDF» has real text; our own PDF writer is vector too, through
  a free library (krilla, answer 1).
- On Windows the system shows the print window: the modern Windows 10/11 print window with its live page preview
  (answer 2), our five «Диаграмма» ticks among its options, and nothing else (answer 5: no PrintDlgEx fallback). The
  printer, copies, page range, paper and orientation come from Windows. The system window closes as soon as Print is
  accepted and Windows then shows no progress and no cancel, so ours keeps a small non-modal status window while the
  pages are made, with «Отмена» (answer 6′, replacing answer 6).
- Page setup on Windows is the system's PageSetupDlg, its sample picture showing our page (answers 2, 3).
- «Сохранить в PDF…» is a separate command (answer 4) — on all three platforms (controller's ruling (b)).
- Linux and macOS keep our egui print dialog (without its «Файл PDF…» entry, ruling (b)), page setup and preview;
  their print to CUPS `lp` becomes vector.

## Goals

1. Every printed page (the Windows print system, our PDF file, the CUPS job) is drawn from one resolution-free
   description of the page, a `Scene`: lines, polygons, ellipses, gradients and glyph runs. No page bitmap.
2. Text stays text, selectable and extractable (Cyrillic included), at exactly the positions egui lays it out.
3. Our preview, the system window's preview and the page-setup miniature are the same picture (one raster path),
   made from the same `Scene` as the print.
4. Windows: the modern print window drives the job (printer, ticket, copies, range); the five ticks are its options.

## Non-goals

- No change to what a page shows or where (page queue, slicing, header / footer, diagram scale rules, margins),
  except the deliberate changes in §8.
- Nothing new to print (no colour options, n-up or duplex of our own: the print system and driver do that).
- No change to the Linux / macOS dialogs beyond the vector PDF and the removed «Файл PDF…» entry.

## Constraints (binding)

- AGENTS.md hard rules (publishing, user data, guard, identity, shell). Tests use synthetic records with non-round
  values.
- Pinned toolchain 1.98.1. Locally Windows builds `x86_64-pc-windows-gnu` (MinGW); CI's Windows test job and its
  release build are `x86_64-pc-windows-msvc` (§4.10). Every new line builds and is tested on both.
- A new dependency is MIT / Apache-2.0 (or compatible) and builds on windows-gnu and windows-msvc with 1.98.1.
- System dialogs and print work run from a message posted to the frame, never inside an egui frame (`sysdlg`, #190,
  #307). No message pump runs inside a frame: that invariant makes `AppPtr` sound today; §4.5 adds a runtime guard
  (`IN_FRAME`) for it and keeps every print-system callback away from `App`.
- Nothing on the maintainer's screen: every check that shows a window runs in a Hyper-V clone (ours only).

## 1. Today's pipeline and what each part becomes

| Part | Today | Windows | Linux / macOS |
|---|---|---|---|
| `printout.rs` `render_page` | decor at `k`, the oscillogram slice (136 ppi then nearest-stretched for a print; supersampled + `shrink_ink` in bands below 1 px/pt), a diagram page (integer scale `s`, merged over the decor), each through `raster::render` into a `Canvas`; a 1 px frame round R drawn into pixels | `page_scene(.., target)` returns a `Scene` (§2.1); `render_page` = `page_scene(.., Target::Raster).rasterise()` | same |
| `raster.rs` | `render_input` = run egui + tessellate + CPU-rasterise | split into `capture` (run egui, keep shapes) and `rasterise` (tessellate + the existing mesh rasteriser + `Poly` + the oversample-and-shrink of §2.6); `Canvas`, `shrink`, `shrink_ink`, `blit` stay | same |
| Print command (Ctrl+P, ribbon, QAT, the preview's «Печать») | our egui «Печать» dialog (`print_ui.rs`) | the modern print window (`modernprint.rs`, §4) | our egui dialog, without the «Файл PDF…» entry |
| The five ticks | our dialog's checkboxes | custom toggle options in the system window, written back to `doc.print_ticks` | our dialog's checkboxes |
| Page preview before printing | our preview (ribbon) | inside the system window, live (our frame is disabled by Windows while it is up), **and** our preview (unchanged UI) | our preview, unchanged |
| Pages to the printer | `spool.rs` `GdiSink`: a 24-bit DIB per page, `StretchDIBits` | Direct2D back end (`d2d.rs`) → `ID2D1PrintControl` → XPS (vector, real text) | krilla PDF (`pdfout.rs`) → `lp` |
| `pdf.rs` | hand-written PDF, one Flate RGB image per sheet | deleted; `pdfout.rs` (krilla) | same |
| PDF file | «Файл PDF…» entry in our dialog's printer list (`PDF_ENTRY`) | command «Сохранить в PDF…» (§4.7) | the same command; the entry goes |
| Page setup | our egui page setup | `PageSetupDlgW` with our page in its sample (§4.8); no printer → a message box | our egui page setup |
| `printstatus.rs` | the printing status window, abort proc, cancel between pages | reworked: a small non-modal window while `MakeDocument` runs — document, page line, «Отмена» calling the package target's `Cancel` (§4.6); the GDI abort proc, its own pump and the frame disabling go | its stub deleted |
| `spool.rs` Windows | GDI DC, DEVMODE stores, «Свойства...» worker and hook, `GdiSink`, the job loop | only the printer queries stay (`printers`, `paper`, `device` for the default printer: our preview and the page setup use them); the rest goes (§5) | `pdf_bytes` → `pdfout`, `lp`, CUPS helpers |
| `sysdlg.rs` | `Job::Print` (never run inside a frame; centring hook for the driver's StartDoc dialog) | `Job::Print` renamed `Job::Outside` (never inside a frame), the centring hook deleted; the print window and the page setup start from it | `Job::Outside` for the CUPS job |

A GDI back end is **not built**: nothing needs it (the page-setup miniature is the raster of §2.6 plus one
`StretchDIBits`).

## 2. The vector path

### 2.1 The Scene

`scene.rs` (new, all platforms; the exact API is pinned in §3):

- A `Scene` is the page's printable area (`Device` size in device px) as a list of layers; a `Layer` is one egui
  capture: its shapes, its device scale (px per point), its offset and clip in device px, whether it rasterises crisp,
  and its oversample (§2.6). `Scene` is `Send`.
- `raster::capture` runs the paint closure as `render_input` does today (three passes, the last kept) at
  `ppp = scale × oversample`, inside `diagram_ui::with_pixel(1 / (scale × oversample))` and, for `Target::Vector`
  only, the vector switch (§2.2). The `crisp` flag is read from `raster::CRISP` **at capture** and stored in the layer:
  `rasterise` never reads a thread-local (it may run on another thread).
- `App::page_scene(fonts, job, idx, preview, target) -> Scene` builds, in this order:
  - oscillogram page: the decor layer (scale `k`), a white filled rect R, the slice layer (scale `rw / client_w`,
    offset R.min, clip R), the frame round R as four 1-device-px filled rects in a device-space layer (a stroked rect
    came out one pixel off at R's left edge against today's pixels, U2);
  - diagram page: the diagram layer first, then the decor layer, then (s = 1, circle / differential) the 5 px splitter
    strip as a filled rect. Drawing the diagram first and the decor over it gives today's merge rule (decor outside R,
    diagram inside) because the decor paints nothing inside R. The diagram layer's offset and clip follow
    `render_page` exactly: `preview` → clipped to R, `PRINT_PAGE` None (both vector / frequency and circle /
    differential clipped); print → circle / differential clipped to R, vector / frequency not clipped and painted with
    the page origin (#191's overflow onto the sheet);
  - no ticks: an empty scene (one white sheet, as today).
- `page_scene` takes `&mut App` as `render_page` does: the diagram pages are painted by the App's own UI methods
  (`render_diagram` → `frequency_ui` / `vector_ui` / `plane_ui`), so a snapshot independent of `App` is not realistic.
  `render_diagram` is split into `capture_diagram(..) -> Layer` and the existing `Canvas` wrapper (Copy's
  `diagram_picture` and `view_picture` keep using the wrapper and never set the vector switch).
- What goes from `printout.rs`: the 136-ppi slice bitmap and its nearest-neighbour stretch, the pixel merge loop, and
  `slice_image` (its supersample / `shrink_ink` banding moves into `rasterise`, §2.6, keeping `slice_oversample`,
  `slice_band_rows`, `SLICE_BAND_PX`, `SLICE_RASTER_MAX_PX`). `App::ink_rect` stays.
- `Device.stock_t` goes **in U7**, with the printer-DC measurement that is its only producer (`spool.rs` `device()`):
  page 1's header pitch is then T = 12 everywhere. There is no printer DC on the modern path, so it could not be
  measured for the job, and our preview would otherwise differ from the print (§8). U2 kept it (no visible change
  before the GDI path goes).
- Until U5 / U7 remove the GDI and bitmap-PDF paths, a real print's slice layer carries `bitmap: Some(136.0)` (U2): it
  is rasterised at 136 ppi and nearest-stretched, today's look; the field goes with the GDI path in U7.
- Memory: a `Target::Vector` layer drops its egui context and textures after capture (the walker needs only the
  shapes and the font bytes); scenes are walked one at a time and dropped, never kept for a whole job.

### 2.2 Vector mode in the painters

Several painters emulate GDI pixel by pixel with meshes of 1×1 rects; captured as shapes they would print as
thousands of tiny squares on a 96-dpi grid. A thread-local switch `scene::vector()` (set by `capture` only for
`Target::Vector` layers made by `page_scene`) makes them emit geometry instead:

| Painter | Screen and raster target (unchanged) | Vector mode |
|---|---|---|
| `lanes.rs` series polyline (`g::aliased_runs` mesh, ~l.1068) | aliased runs | one `PathShape` line per run of `polyline_runs` (its #170 / #243 rules kept: runs broken at non-finite samples, or carried through them on the baseline), stroke 1 pt; decimated to first / min / max / last per device column (`1 / ctx.pixels_per_point()` pt) when a lane has more than 2 samples per column |
| `lanes.rs` `sample_mark` | 4×4 pixel ring; since #625 a solid 3×3 dot | `CircleShape` radius 1.5 pt, white fill, 1 pt stroke; since #625 filled in the curve's colour, no stroke |
| `diagram_ui.rs` `paint_region` (scanline runs: translucent even-odd fill + `FrameRgn` edge) | runs | an extension polygon (below) for the fill; the rings as closed 1 px polylines for the frame |
| `diagram_ui.rs` `gdi_pixels` / `gdi_dots` / `circle_pixels` / `line_pixels` (s = 1 look only) | pixels | the circle / line as a stroke, dotted as a dash 3 on / 3 off (device px) |
| `lanes::gradient`, the frequency bars' GradientFill | 4-vertex mesh | unchanged: the walker recognises a two-colour axis-aligned quad (§2.3) |

The extension polygon: egui's `PathShape` fills only convex shapes, so a concave even-odd region travels as
`Shape::Callback` whose `rect` is the polygon's bounds (the tessellator culls a callback by its rect against the clip)
and whose payload (`Arc<dyn Any + Send + Sync>`) is `scene::Poly`. The walker downcasts it; `rasterise` handles
`Primitive::Callback` with a `Poly` payload by filling it with the existing scanline code (`dg::scanline_spans`), so
every raster shows it. On screen nothing changes (the switch is off); the raster target keeps today's pixel painters.

### 2.3 The walker (device space)

`vector.rs` (new, all platforms): `walk(scene, sink)` flattens each layer's shapes into device coordinates (`offset +
pos × scale`) and calls the device-space `Sink` (pinned in §3). Rules it applies once, so every back end agrees:

- **Widths**: `w_dev = w_pt × scale`; anything under 1 device px becomes 1 device px. Strokes are centred on their
  path (epaint 0.29's `RectShape` and `PathShape` alike), and the back ends draw them centred too.
- **Colours / alpha**: egui colours are premultiplied sRGB; the walker un-premultiplies. Text colour: the section's
  colour with `Color32::PLACEHOLDER` replaced by the shape's `fallback_color`, then `override_text_color`, then
  `opacity_factor` — as epaint's tessellator does. Opaque → plain colour; translucent → passed with its alpha (only
  `paint_region`'s FILL_ALPHA fill and the comments' selected-area red occur on pages); both back ends have real
  transparency.
- **Shapes**: `Vec` flattened; `Noop` skipped; `Rect` → rect fill / stroke (rounding > 0 → a rounded path; a rect with
  `fill_texture_id` other than the font atlas or `blur_width > 0` → the `image` fallback); `Circle` / `Ellipse` →
  ellipse; `Path` → fill (convex) then stroke (`ColorMode::UV`, unused on pages: its first colour, debug assert);
  `QuadraticBezier` → cubic; `CubicBezier` → bezier; `LineSegment` → stroke; `Text` → glyph runs; `Callback` with
  `Poly` → `fill_poly`, other callbacks dropped (debug assert).
- **Meshes**: untextured: an axis-aligned quad of one colour → `fill_rect` (adjacent same-colour rects in a row
  merged); a two-colour axis-aligned quad → `gradient_rect`; other triangles: same-colour triangles of one mesh merged
  into one `fill_poly` (no seams in PDF viewers), `gradient_tri` when vertex colours differ. A textured mesh other than
  text (none on pages today) → `image` of its bounds rasterised at device resolution: nothing is dropped silently.
- **Text**: for each `TextShape`, each row, each glyph, the face is resolved exactly as egui resolves it: the
  section's family list in `FontDefinitions.families` (for the app: tahoma, dejavu, then egui's defaults Ubuntu-Light,
  NotoEmoji-Regular, emoji-icon-font; bold: tahoma-bold first; the tests use `FontDefinitions::default()` alone, so
  nothing assumes Tahoma), the first face whose cmap has the char (ttf-parser on the same bytes). A char no face has is
  drawn by egui as its replacement glyph: the walker emits that glyph and keeps the original char as the run's text.
  Consecutive glyphs with the same face, size, colour and row make one `GlyphRun` (§3):
  - `x` = device x of each glyph (galley pos + `glyph.pos.x`, transformed): egui's layout, not the font's;
  - size and baseline copy epaint 0.29's arithmetic verbatim (`Fonts::font_impl`, fonts.rs ~l.782–793; `FontImpl::new`,
    font.rs ~l.95–125): `scale_px = round(size × ppp × H / upem × tweak.scale)` with `H` = ab_glyph's
    `height_unscaled` (ttf-parser `ascender − descender`, which honours OS/2 typo metrics when USE_TYPO_METRICS is
    set); the em in device px is `scale_px × upem / H` — about `size × ppp` for every face, DejaVu included (the
    em-sized Tahomas have `H = upem`). The y offset is `scale_in_points × tweak.y_offset_factor + tweak.y_offset −
    (1 − tweak.scale) × 0.5 × height`, from the pre-round scale, rounded to the capture pixel (0.1714 em for the
    em-sized Tahoma, main.rs `em_sized`);
  - `angle` and `pivot` from `TextShape.angle` (radians, clockwise, round the galley's top-left `pos`; the frequency
    page's vertical labels, `diagram_ui.rs` ~l.1809);
  - underline / strikethrough / section backgrounds → rects and lines.
- `Recorder` (cfg test): a `Sink` that logs the calls — the unit tests' view of a page.

### 2.4 Direct2D back end (`d2d.rs`, Windows)

A `Sink` drawing on an `ID2D1DeviceContext` whose target is a fresh `ID2D1CommandList` per page:

- **Placement** (pinned in §3): every transform the sink sets is `local × page`, where `page` maps device px to DIPs
  (`96 / dpi`) and moves the scene to the imageable area's origin on the sheet (`Device.offset` in DIPs). XPS pages
  are whole sheets, so the offset matters; `SetTransform` replaces the whole transform, so a rotation is always
  composed with `page`, never set alone. `Matrix3x2::rotation` takes **degrees** (`D2D1MakeRotateMatrix`); egui's
  angle is radians.
- solid brushes cached per colour within a page; strokes with `DrawGeometry` / `DrawLine`, widths per §2.3, one
  `ID2D1StrokeStyle` with flat caps, miter joins and an explicit miter limit (10), a second for dashes (D2D dash
  lengths are multiples of the stroke width: the sink divides the device-px dash by the width);
- paths through `ID2D1PathGeometry` (`D2D1_FILL_MODE_ALTERNATE` for even-odd, `WINDING` otherwise); ellipses,
  beziers; gradients through `ID2D1LinearGradientBrush`; translucent fills through brush opacity;
- clips with `PushAxisAlignedClip` / `PopAxisAlignedClip` (aliased), one level: a new clip pops the previous one;
- text: **`ID2D1DeviceContext::DrawGlyphRun(origin, run, Some(description), brush, NATURAL)`** with the run's glyph
  ids and advances (differences of our `x`) and a `DWRITE_GLYPH_RUN_DESCRIPTION` holding the run's text as UTF-16 and
  its cluster map (one glyph per char: the identity, a char outside the BMP taking two UTF-16 units that map to the
  same glyph). The print control writes XPS `Glyphs` from the command list; without the description it has no
  Unicode to write, so a PDF made by Microsoft Print to PDF would have no extractable text. The font faces are made
  once per process from **our** bytes (`IDWriteFactory5::CreateInMemoryFontFileLoader` → register →
  `CreateInMemoryFontFileReference` → `IDWriteFactory::CreateFontFace`), keyed by `FaceKey`, so the printed glyphs are
  the preview's;
- `image` with `CreateBitmap` + `DrawBitmap` (the "nothing dropped" fallback only).

The D2D factory is `D2D1_FACTORY_TYPE_MULTI_THREADED` (MakeDocument runs on a print-system thread, §4.5); the D3D11
device is hardware with `D3D11_CREATE_DEVICE_BGRA_SUPPORT`, WARP when that fails.

Checked on this PC (scratch `try/d2d-try`, no window), `windows` 0.58 on windows-gnu / 1.98.1:
- the em-sized Tahoma, the fontfix'd em-sized Tahoma Bold and DejaVu load through the in-memory loader as they are
  (stale checksums accepted); DirectWrite's glyph ids equal ttf-parser's; all three fonts have `fsType` 0;
- a page drawn into a WIC-bitmap target: clipped 2000-point polyline, gradient, even-odd translucent star (hole white,
  fill (255, 166, 166) = 0.35 red over white), Cyrillic regular and bold runs, DejaVu arrows, a rotated label. The
  runs follow **our** x: +3 px per glyph on a 28-glyph run widened the ink by exactly 81 px (3 × 27);
- the same drawing recorded into an `ID2D1CommandList` on WARP and replayed: no byte differs by more than 8;
  recording 0.26 ms, a direct page about 4 ms;
- (`src/bin/sink.rs`) a command list streamed into our own `#[implement(ID2D1CommandSink)]` logger: the
  `DWRITE_GLYPH_RUN_DESCRIPTION` given to `ID2D1DeviceContext::DrawGlyphRun` is recorded in the list (text «Фаза Б»,
  cluster map 0–5), a run drawn without one has none; brush opacity 0.35, the aligned clip, the stroke width and a
  rotation of −π/2 converted to −90° and composed with a page transform (scale 0.16, offset 30, 40 DIP) all arrive as
  given. This logger is also how U6 tests the sink on CI (§6);
- in a clone (U1, 2026-12-02): `ID2D1PrintControl` with these fonts and descriptions printed to Microsoft Print to PDF
  gives extractable text on every run (Cyrillic, the rotated label), no image and our own glyphs as embedded subsets;
  through the XPS writer every `Glyphs` carries its `UnicodeString` — and none without the description.

### 2.5 PDF back end (`pdfout.rs`, krilla, all platforms)

`pdfout::Writer::new(dev)`, `.page(&scene)` per page (walked at once, the scene then dropped), `.finish() ->
Vec<u8>`. Per scene a page of the sheet's size in points, the printable area placed at the device offset, device px →
pt by `72 / dpi`, y kept top-down by one page transform. Paths / fills / strokes / clip (`push_clip_path`) / gradients
(`LinearGradient`) map one to one; translucent fills use `Fill.opacity`. Text: `draw_glyphs` with `KrillaGlyph {
glyph_id, text_range, x_advance }` from the run (advances = our `x` differences in em; `text_range` = the byte range of
glyph i's char in the run's text), the font being **our** bytes; krilla subsets them and writes ToUnicode. Rotation via
`push_transform` (krilla / tiny-skia rotations are in degrees, like D2D's). The PDF file keeps today's job device
(`Device::sheet(setup, PDF_DPI)`, 300 dpi), so its layout is today's.

Checked (scratch `try/krilla-try`, krilla 0.8.2, `default-features = false`): builds on windows-gnu with 1.98.1 in
33 s; Cyrillic placed glyph by glyph extracts with `pdftotext -enc UTF-8`, from the raw Tahoma and from the app's
modified bytes (em-sized regular, fontfix'd bold); no image XObject; a page of 20 × 4000-point polylines + text + a
translucent clipped fill = 569 KB (undecimated), 10 pages in 0.96 s.

### 2.6 The rasters: our preview, the system window's preview, the page-setup miniature

The raster target keeps today's look by construction:

- `page_scene(.., Target::Raster)` captures a layer whose device scale is under 1 at `scale × ss` (`ss =
  slice_oversample(size, scale)`, its #277 cap kept) and records `oversample = ss`; `Scene::rasterise` rasterises such
  a layer at that density in bands of output rows (`slice_band_rows`, at most `SLICE_BAND_PX` raster pixels each, the
  tessellation done once) and shrinks each band keeping ink (`shrink_ink`) into its device rect. That is today's
  `slice_image` moved from `render_page` into the raster of a layer. In practice it is the slice layer at 110 dpi
  (R ≈ 736 px against a client width of 1000–1900 pt: 0.4–0.7 px a point). Layers at 1 px a point or more are
  captured at their scale, as today. Diagram layers rasterise crisp as today.
- Why not simply "1 device px minimum + crisp": measured (`try/thin-try`, egui 0.29.1, feathering off): at 0.3 /
  0.49 / 0.7 px a point, twelve 1-pt horizontal lines placed as `oscgeom::px_hline` places them hit only 7 / 8 / 13
  pixel rows (lines lost in a beat pattern: epaint fades a thin line only when feathering is on, and `px_snap` puts a
  line whose width rounds to 0 px on a pixel boundary), and 11-pt text is laid out 4 / 6 / 10 px high. `with_pixel`
  lifts only `diagram_ui`'s own strokes. A galley cannot be supersampled after capture (its glyphs are rasterised at
  the capture ppp), so the oversample must happen at capture.
- **One raster path for the three previews.** The display path of our preview (`print_ui.rs` ~l.632–651: the sheet
  at `PREVIEW_DPI` = 110, shrunk to the shown pixels with `shrink`, the diagram's `ink_rect` region with `shrink_ink`)
  is extracted by U2 into `printout::preview_pixels(sheet: &Canvas, job: &Job, idx, want: [usize; 2]) -> Canvas`, and
  used by our preview, by `MakePage` (§4.3) and by the miniature (§4.8). A wanted size above the 110-dpi sheet is
  captured at the wanted dpi instead (no enlargement). So the three are literally the same picture.

## 3. Interfaces between units (pinned)

Units build against these; a change is agreed with the controller first.

- **`scene.rs`**: `pub enum Target { Vector, Raster }`. `pub struct Scene { pub size: (usize, usize) /* device px */,
  pub dpi: f32, pub fonts: Arc<FontBytes>, pub layers: Vec<Layer> }`, `impl Scene { pub fn white(w, h, dpi) -> Scene;
  pub fn rasterise(&self) -> Canvas }`. `pub struct Layer { pub shapes: Vec<ClippedShape>, pub size: Vec2 /* points;
  with scale and offset the layer's device rect */, pub scale: f32 /* device px per point */, pub offset: Vec2 /* device
  px */, pub clip: Option<Rect> /* device px */, pub crisp: bool, pub oversample: f32, pub bitmap: Option<f32> /* the
  real print's 136-ppi slice bitmap, until U7 removes it */, pub raster: Option<RasterParts> /* egui ctx + textures;
  None for Target::Vector */ }` (`size` and `bitmap` added by U2, accepted).
  `pub struct Poly { pub rings: Vec<Vec<Pos2>> /* layer points */, pub even_odd: bool, pub fill: Color32 }`.
  `pub fn vector() -> bool`, `pub fn with_vector<R>(f: impl FnOnce() -> R) -> R`.
  `pub struct FaceKey { pub name: String /* key of FontDefinitions.font_data */, pub index: u32 }`;
  `pub struct FontBytes` = `HashMap<FaceKey, Arc<[u8]>>` built once from the job's `FontDefinitions` (the bytes egui
  got), shared by every scene of a job.
- **`raster.rs`**: `pub fn capture(size_pt: Vec2, ppp: f32, oversample: f32, fonts: &FontDefinitions, paint: impl
  FnMut(&egui::Context)) -> Layer` (crisp from `CRISP` at that moment; `Target::Vector` callers drop `raster`).
- **`printout.rs`**: `App::page_scene(&mut self, fonts: &FontDefinitions, job: &Job, idx: usize, preview: bool,
  target: Target) -> Scene`; `App::render_page(..) -> Canvas` = `page_scene(.., Target::Raster).rasterise()`;
  `pub fn preview_pixels(sheet: &Canvas, job: &Job, idx: usize, want: [usize; 2]) -> Canvas` (a wanted size at or
  above the sheet returns the sheet, as today; capturing at a higher dpi is the caller's, U7 / U8);
  `App::capture_diagram`.
- **`vector.rs`**: `pub fn walk(scene: &Scene, sink: &mut dyn Sink)`; `pub struct Rgba8 { r, g, b, a }` (straight
  sRGB); `pub struct Placement { pub offset_dip: (f32, f32), pub dip_per_px: f32 }` (used by `d2d.rs`).
  All coordinates in device px of the printable area (origin its top-left), all widths and dash lengths in device
  px, strokes centred.
  `pub trait Sink { fn clip(&mut self, r: Option<Rect>) /* absolute, replaces the current one; None = page */;
  fn fill_rect(&mut self, r: Rect, c: Rgba8); fn fill_poly(&mut self, rings: &[Vec<Pos2>], even_odd: bool, c: Rgba8);
  fn stroke(&mut self, pts: &[Pos2], closed: bool, width: f32, c: Rgba8, dash: Option<(f32, f32)>);
  fn ellipse(&mut self, centre: Pos2, radius: Vec2, fill: Option<Rgba8>, stroke: Option<(f32, Rgba8)>);
  fn bezier(&mut self, pts: &[Pos2] /* start + 3 per segment */, closed: bool, fill: Option<Rgba8>, stroke:
  Option<(f32, Rgba8)>); fn gradient_rect(&mut self, r: Rect, c0: Rgba8, c1: Rgba8, vertical: bool);
  fn gradient_tri(&mut self, p: [Pos2; 3], c: [Rgba8; 3]); fn glyph_run(&mut self, run: &GlyphRun);
  fn image(&mut self, r: Rect, w: usize, h: usize, rgba: &[u8]); }`.
  `pub struct GlyphRun { pub face: FaceKey, pub em: f32 /* device px */, pub color: Rgba8, pub origin: Pos2 /*
  baseline of glyph 0, unrotated */, pub angle: f32 /* radians, clockwise */, pub pivot: Pos2, pub glyph_ids:
  Vec<u16>, pub x: Vec<f32> /* device x of each glyph, unrotated */, pub text: String /* glyph i stands for the i-th
  char */ }`. Back ends derive krilla's `text_range` and DirectWrite's UTF-16 string and cluster map from `text`.
- **`pdfout.rs`**: `pub struct Writer`; `Writer::new(dev: &Device) -> Writer`, `fn page(&mut self, scene: &Scene)`,
  `fn finish(self) -> Vec<u8>`.
- **`d2d.rs`** (Windows): `pub struct D2d` (factory, device, context, DirectWrite factory, face cache);
  `D2d::new() -> windows::core::Result<D2d>`;
  `D2d::page_list(&mut self, scene: &Scene, place: Placement) -> Result<ID2D1CommandList>`;
  `D2d::print_control(&self, target: &IPrintDocumentPackageTarget) -> Result<ID2D1PrintControl>`.
- **`printout::printmath`** (all platforms; used by `modernprint.rs` and `pagesetup_win.rs`) pure functions:
  `pub fn ticket_device(sheet_dip: (f32, f32), imageable_dip: Rect, dpi_x: u32, setup: &PageSetup) -> Device`
  (dpi 600 when 0); `pub fn page_list(ranges: &[(u32, u32)], count: usize) -> Vec<usize>` (1-based inclusive ranges →
  0-based indices; empty ranges = all); `pub fn placement(dev: &Device) -> Placement`.
- **`sysdlg.rs`**: `Job::Outside(Box<dyn FnOnce() -> bool + Send>)` replaces `Job::Print`: never run inside a frame
  (`in_frame_ok` false), no centring.

## 4. Windows: the modern print window

The Windows 10/11 print window (Windows.Graphics.Printing `PrintManager`), opened for our plain Win32 window through
`IPrintManagerInterop`.

### 4.1 Startup and availability

- At the first print: `RoGetActivationFactory("Windows.Graphics.Printing.PrintManager")` as `IPrintManagerInterop`,
  `GetForWindow(minsize::frame())` (the frame both runners subclass) → `PrintManager`, kept in `App.print.modern`;
  `PrintTaskRequested` registered once and removed in `on_exit`. The UI thread is an STA: winit calls `OleInitialize`
  because the viewport enables drag and drop (main.rs ~l.494), and the software runner creates its window from the
  same viewport through `egui_winit::create_window` (U1: the software runner's UI thread is the main STA; the GPU
  runner was not measured, it uses the same viewport).
- Probed in `print_open`, before anything is shown: the manager (factory, `GetForWindow`, `IsSupported()`),
  `DWriteCreateFactory::<IDWriteFactory5>` (Windows 10 1703+, the in-memory font loader), and
  `ApiInformation::IsMethodPresent("Windows.Graphics.Printing.OptionDetails.PrintTaskOptionDetails",
  "CreateToggleOption")` (feature `Foundation_Metadata`). Any failure: the existing failure box (`MSG_PRINT_FAILED`,
  «Не удалось запустить задание печати.») and nothing else (answer 5). «Сохранить в PDF…» still works.
- Under `cfg(test)` `print_open` never touches WinRT: it records the request through a seam (`App.print.task` set,
  no window), so the Ctrl+P / preview «Печать» tests keep a Windows variant.

### 4.2 Command::Print and the task

1. `print_open` (Windows): refused while `App.print.task` is set (a task is up or its pages are being made). It builds
   the shared `PrintRequest` (document serial, title, ticks, page setup, the job generations of §4.3, the cancel flag
   of §4.6) in an `Arc<Mutex<_>>`, keeps a clone in `App.print.task`, and starts `sysdlg::Job::Outside` whose body
   calls `ShowPrintUIForWindowAsync(frame)`. That async operation completes about 100 ms later as soon as a **task
   exists** — it does not wait for the window (U1). Its `Completed` handler: `true` → nothing (the window's end is the
   task's `Completed`, item 5); `false`, an error, or `GetResults` failing with `0x80070015` (no task was made, no
   window) → posts "task done" so Print never stays dead.
2. `PrintTaskRequested` (an MTA worker; it touches only the request): `CreatePrintTask(title, handler)`; the handler
   (another worker) makes **a new source object for this task** and calls `SetSource` with it (the preview target is
   per task, §4.3). The task's options: `Orientation` from the request's `PageSetup.portrait`; copies 1;
   `PageRangeOptions`: all pages and a custom set allowed, current page not offered. `DisplayedOptions` is cleared and
   refilled with copies, custom page ranges, orientation, media size, duplex, colour mode, then our five toggles
   (`CreateToggleOption("fv.tick0".."fv.tick4", TICK_LABELS[k])`, values from the request's ticks). Windows shows only
   the options the printer supports (copies, duplex and colour are hidden for Print to PDF and the XPS writer); our
   toggles appear in the main options column, in our order, as labelled On / Off switches (U1).
3. `OptionChanged` (an MTA worker, a different one each time):
   - our ids `fv.tickN`: the new value goes into the request's ticks at once, a "write ticks" item is posted to the
     print queue (the document's `print_ticks`, found by serial; kept whatever the outcome, as today), then
     `source.InvalidatePreview()` — **only here**;
   - standard ids (`PageOrientation`, `PageMediaSize`, `com.microsoft.JobCustomPageRange`) and the id-less events
     (one at start, one per printer change, one when Print is pressed): ignored. The system re-paginates by itself
     for paper, orientation and printer, sometimes before our handler runs; an extra `InvalidatePreview` of ours made
     two `Paginate` overlap (U1).
4. While the system window is up Windows disables our frame; it is enabled again while `MakeDocument` runs (U1). The
   driver's own dialog (Print to PDF's "Save Print Output As") runs in our process on a print thread before
   `MakeDocument`, frame disabled; it needs no centring hook. Cancelling it returns to the print window (no
   `MakeDocument`, no `Completed` yet).
5. The task's `Completed` (an MTA worker after a print, the preview thread after a cancel): posts "task done" with its
   status (`Submitted`, `Canceled`, `Failed`); the queue item clears `App.print.task`, closes our status window if it
   is up, and for `Failed` shows `MSG_PRINT_FAILED` (Windows shows nothing and leaves a 0-byte file).
6. While pages are being made the frame is usable: documents are found by serial; Print is refused (a design choice,
   one job at a time with one status window — Windows itself would open a second working window); Page setup and
   «Сохранить в PDF…» are allowed (they share nothing with the task). Windows remembers the last printer across tasks
   and restarts.

### 4.3 Our source (`modernprint.rs`)

One COM object per task, `#[implement(IPrintDocumentPageSource, IPrintPreviewPageCollection, IPrintDocumentSource)]`.
It is agile, so the print system calls it on its own threads, **not serialised**: after a printer change two
`Paginate` overlapped and a `MakePage` ran during one (U1). Its state sits behind `Mutex`es, never `RefCell`.

- **Job generations.** The request holds `next_gen: u64` and `newest: Option<(u64, Job)>` (the newest *complete* job).
  Each `Paginate` takes `gen = next_gen++` when it starts; its job is stored only if `gen` is newer than `newest`'s
  (a stale paginate never replaces a newer job), and only then is its page count sent. `MakePage` uses `newest`
  (never a half-made job); a `MakePage` that arrives before any complete job waits for the first one (it is queued
  behind it in the FIFO, §4.5).
- `GetPreviewPageCollection(doc_target)`: the preview target is **not** a `QueryInterface` of the argument
  (`E_NOINTERFACE`, U1): it is `doc_target.GetPackageTarget(&ID_PREVIEWPACKAGETARGET_DXGI,
  &IPrintPreviewDxgiPackageTarget::IID)`, with `ID_PREVIEWPACKAGETARGET_DXGI` = `1a6dd0ad-1e2a-4e99-a5ba-91f17818290e`
  as **our own constant** (not in `windows` 0.58). It is kept in this task's source only (a second task reaching the
  first task's target failed with `0x80010108`, U1); returns itself.
- `Paginate(current, options)`: `current` is `0xFFFF_FFFF` the first time, then the page shown. `options` as
  `PrintTaskOptions`; `GetPageDescription(1)` gives `PageSize`, `ImageableRect` (DIPs) and `DpiX` / `DpiY`
  (Print to PDF and the XPS writer: imageable rect = the whole sheet, 600 × 600 dpi; A4 landscape 1122.52 × 793.70
  DIP, U1); `ticket_device` makes the `Device` (dpi = `DpiX` for line widths and the diagram scale; geometry in DIPs,
  so `DpiY` ≠ `DpiX` does not matter), with the page setup's margins inside it, `attrib_dpi` = the same dpi. It takes
  its generation, **posts** a "paginate" item (make the job with the request's current ticks, store it by the
  generation rule, then `SetJobPageCount(FinalPageCount, max(n, 1))` from the queue — accepted from another thread
  and later, U1) and **returns `S_OK` at once**. The preview's page count is the job's whole count: Windows ignores the
  custom range there (U1).
- `MakePage(desired, w, h)`: `desired` = `0xFFFF_FFFF` (`JOB_PAGE_APPLICATION_DEFINED`, our constant) means page 1 — the
  first `MakePage` after each `Paginate` asks for it; then 1-based. It **posts** a "preview page" item and **returns
  `S_OK` at once**. The item takes `newest`'s job with only `dev` replaced by a raster device (110 dpi, or the wanted
  dpi when larger — the plan and `attrib_dpi` kept, so the slicing is the print's), makes the page's scene with
  `preview = false` (the system window shows what prints), rasterises it and brings it to the wanted size with
  `preview_pixels`. Wanted pixels = `w`, `h` (DIPs) × the monitor's dpi / 96 (`dpi::dpi()`). No ticks: a white sheet.
  The pixels are the initial data of a `DXGI_FORMAT_B8G8R8A8_UNORM` D3D11 texture (`D3D11_BIND_RENDER_TARGET |
  D3D11_BIND_SHADER_RESOURCE`) whose `IDXGISurface` goes to `DrawPage(desired, surface, dpi, dpi)` with the same dpi
  — pixel-exact at 150 % (U1; Direct2D on the surface also worked, uploaded pixels are enough). If making the page
  fails, the item draws a white page: an `E_FAIL` or a page never drawn leaves «Loading preview» for good with no
  message (U1).
- `MakeDocument(options, package_target)` **blocks** until the document is closed (an MTA worker). The `Device` is
  rebuilt from **its own** `options` (`GetPageDescription(1)`), the job remade with the request's ticks.
  `D2d::print_control(package_target)`. The pages are the queue filtered **by us** through `page_list` with the task's
  `CustomPageRanges` when the custom set is chosen (Windows passes the range — "2-3" → [(2, 3)] — but prints every
  page it is given, U1), else all. For each page: a "scene" item through the queue (waited for, §4.5), `D2d::page_list`
  with `placement(dev)`, `AddPage(list, sheet size in DIPs)`, the scene dropped, the status window's page line moved
  on, the cancel flag checked (§4.6); then `Close`. Copies and collation are the ticket's, done by the print system.

### 4.4 The page device and the page setup

- Paper and orientation come from the window's ticket; margins from our `PageSetup`. An orientation chosen in the
  window is used for that job only and not written back (designer's decision: the page setup stores it).
- Our own preview (unchanged UI) has no application printer any more: it lays the pages on the **default** printer's
  paper, margins and dpi (`spool::printers` / `paper` / `device`, kept), A4 without a printer, with the page setup's
  orientation.

### 4.5 Threading and access to `App`

The rule: **no print-system callback or event handler touches `App`.** `windows` 0.58 makes every `#[implement]`
object and every `TypedEventHandler` agile, and U1 measured the result: nothing arrives on the UI thread —
`PrintTaskRequested`, the source handler, `OptionChanged`, `MakeDocument` and the task's progress events on MTA
workers; `GetPreviewPageCollection`, `Paginate` and `MakePage` on neutral-apartment threads; `CreatePrintTask`,
`SetSource` and `InvalidatePreview` return at once and their follow-ups come later on other threads.

- **The print queue** (`printq.rs`, Windows): a process-wide `Mutex<VecDeque<Item>>`; `post(item)` pushes and
  `PostMessageW(minsize::frame(), WM_APP + 0x52)`; `minsize`'s subclass runs `printq::run_all()` on that message
  (a round trip took 0–210 ms in U1). Items: paginate (make the job, count), preview page, scene (for MakeDocument),
  write ticks, open / update / close the status window, task done. One FIFO.
- `run_all` reaches `App` through `AppPtr` (moved from `print_ui.rs` to `printq.rs`, its safety comment extended): a
  static `Mutex<Option<AppPtr>>` set when the frame is subclassed and cleared in `on_exit` before `App` drops (and on
  the frame's `WM_DESTROY`); a cleared pointer fails the item. An atomic `IN_FRAME`, set around `App::update` (both
  runners), makes `run_all` re-post itself instead of running inside a frame. `run_all` calls the print system only
  to answer (`SetJobPageCount`, `DrawPage`), which return at once; it never waits on a print thread.
- **Paginate and MakePage post and return** (their answers come from the queue item). **MakeDocument blocks**: per
  page it posts a "scene" item and waits on a channel with a 30 s timeout; on timeout, a cleared pointer or a failed
  page it ends the document (`Close`) with an error, so the task's `Completed` is `Failed`.
- A callback that finds itself on the UI thread (thread id kept at startup; not seen in U1) runs its item inline after
  checking `IN_FRAME` (set: the item fails, debug assert); it never waits on itself.
- Scenes cross threads (`Scene: Send`); the D2D factory is multi-threaded; DirectWrite's shared factory is
  thread-safe.

### 4.6 Progress, cancel and failure (answer 6′)

The system window closes as soon as Print (or the driver's file name) is accepted, and Windows then shows no progress
and no cancel (U1). Ours keeps a small status window on Windows:

- `printstatus.rs`, reworked: the same native window of our own composition (caption with the program's name, centred
  over the frame), now **non-modal** — the frame is not disabled, the window has no message pump of its own (it lives
  in the UI thread's loop) — with two rows, «Документ:» and «Страница:» (`Стр. n из m`), and the «Отмена» button
  (Enter / Space / Esc as today, handled by the window itself since winit's loop does not run `IsDialogMessage`).
  The printer and port rows go (the modern path does not tell us the printer).
- `MakeDocument` posts "open the status window" before its first page, "page n of m" after each `AddPage`, and "close"
  after `Close`; the task's `Completed` also closes it.
- «Отмена» sets the request's cancel flag (an atomic). `MakeDocument` checks it before each page and then calls
  `IPrintDocumentPackageTarget::Cancel()`: the task completes `Canceled` at once, a later `AddPage` fails
  `0x8007003F` and `Close` `0x8899002B` (both expected after a cancel, not reported), and a file printer leaves a
  0-byte file (U1). A page already being made finishes first (cancel between pages, as today).
- A job removed in the spooler (Windows' print queue) does not reach us (U1: `Submitted`, the PDF whole); nothing to do.
- A page that cannot be made (document closed, `App` gone, timeout) ends `MakeDocument` with an error; the task's
  `Failed` shows `MSG_PRINT_FAILED`.

### 4.7 «Сохранить в PDF…» (all platforms, ruling (b))

- `Command::SavePdf`: a fourth item after «Печать» in the application menu's print submenu (`ribbon.rs` ~l.388) and
  the QAT print menu (~l.1553, one row more): «Сохранить в PDF…», «Сохранение активного документа в файл PDF»,
  `Icon::Save`, enabled with a document. It joins the commands that leave the bar position alone until their dialog
  is answered (`app.rs` ~l.2471, #232 / #258).
- It runs today's PDF path: the document's stored ticks, the page setup, `Device::sheet(setup, PDF_DPI)`; the pages are
  made and walked into a `pdfout::Writer` one by one **before** the save dialog (`sysdlg::Job::Save`), and the finished
  bytes are written when it answers (today every page is held as a 300-dpi bitmap across the dialog).
- Linux / macOS: our print dialog's «Файл PDF…» entry (`PDF_ENTRY`) and its branch in `print_run` go; with no CUPS
  printer the dialog lists none and «Сохранить в PDF…» is the way to a file.

### 4.8 System page setup (`pagesetup_win.rs`)

Q7 answered with the approval (2026-12-02): printer button and paper choice greyed out, as designed here.

- Command::PageSetup (Windows) starts `sysdlg::Job::Outside` running `PageSetupDlgW` (owner `sysdlg::owner()`), flags
  `PSD_INHUNDREDTHSOFMILLIMETERS | PSD_MARGINS | PSD_ENABLEPAGEPAINTHOOK | PSD_DISABLEPRINTER | PSD_DISABLEPAPER |
  PSD_NOWARNING`. `rtMargin` from `PageSetup.margins`; `hDevMode` a movable `HGLOBAL` (`GlobalAlloc`, the default
  printer's DEVMODE copied in with the stored orientation); the returned `hDevMode` / `hDevNames` are read (the
  orientation) and freed.
- **No printer installed** (ruling (a)): `PageSetupDlgW` fails with `PDERR_NODEFAULTPRN` (`CommDlgExtendedError`);
  ours then shows a message box «Для параметров страницы нужен принтер. Установите принтер в Windows.» (MB_OK,
  information) and nothing else. No egui page setup is kept on Windows.
- **The paint hook** (on the UI thread, inside the dialog's modal loop, outside frames; it reaches `App` through
  `AppPtr` where U8 finds it — `print_ui.rs` in wave 1 — after checking `IN_FRAME`):
  - `WM_PSD_PAGESETUPDLG`: records paper and orientation; FALSE.
  - `WM_PSD_FULLPAGERECT`: records the sheet rect; FALSE (TRUE would stop every later message of the sequence).
  - `WM_PSD_MARGINRECT`: records the margin rect; FALSE.
  - `WM_PSD_GREEKTEXTRECT`: paints the whole sheet into the recorded full-page rect (R landing on the margin rect),
    redraws the margin rect as a dotted frame over it (the sheet covered the stock one), answers TRUE. Without a
    document, FALSE (the stock picture).
  - The margins: read from the dialog's four margin edits (`edt4`–`edt7`, millimetres with
    `PSD_INHUNDREDTHSOFMILLIMETERS`, parsed with the locale's decimal sign); if unreadable, from the margin rect's
    proportions in the full-page rect.
  - The picture: the active document's first page laid out at 110 dpi for that paper, orientation and margins,
    rasterised and shrunk by `preview_pixels` to the full-page rect's pixel size (§2.6), then `StretchDIBits` 1:1.
    Cached by (document serial, paper, orientation, margins): the sample repaints on every keystroke.
- OK: margins and orientation stored as today (the `Print Parameters` keys), with the existing `margins_invalid` rule
  (an invalid result keeps the old values).
- Linux / macOS keep the egui page setup.

### 4.9 The `windows` crate: features, size, build time (measured)

- `windows` 0.58 is already linked (accesskit_windows, through egui-winit). Direct dependencies on the same versions
  under `[target.'cfg(windows)'.dependencies]`: `windows-core = "0.58"` (`#[implement]` expands to `::windows_core`
  paths) and `windows = "0.58"` with: `implement`, `Foundation`, `Foundation_Collections`, `Foundation_Metadata`,
  `Foundation_Numerics`, `Graphics_Printing`, `Graphics_Printing_OptionDetails`, `Win32_Foundation`,
  `Win32_System_Com`, `Win32_System_WinRT`, `Win32_System_WinRT_Printing`, `Win32_Storage_Xps`,
  `Win32_Storage_Xps_Printing`, `Win32_Graphics_Printing` (the preview target's `GetPackageTarget`, U1),
  `Win32_Graphics_Direct2D`, `Win32_Graphics_Direct2D_Common`, `Win32_Graphics_Direct3D`, `Win32_Graphics_Direct3D11`,
  `Win32_Graphics_Dxgi`, `Win32_Graphics_Dxgi_Common`, `Win32_Graphics_DirectWrite`, `Win32_Graphics_Imaging`.
  `ttf-parser = "0.25"` becomes a direct dependency (all
  platforms; today transitive through ab_glyph). When eframe moves accesskit to another `windows`, ours follows.
- Size (measured on gnu, `try/d2d-try` and `try/base-min`, release + thin LTO): the features alone add nothing (the
  same program is byte for byte 416,049 bytes without and with them); the probe's code adds 0.33 MB unstripped /
  0.24 MB stripped; estimate for the finished Windows path ≤ 0.5 MB on today's 15.6 MB gnu exe. krilla adds ~2.5 MB on
  every platform. The msvc release size is taken from CI's artifact by U9.
- Build time: the `windows` crate with these features compiles in about 25 s (release) instead of about 3 s, once per
  clean build.

### 4.10 Building and testing on gnu (local) and msvc (CI) — ruling (d)

- Nothing in the new code depends on the ABI: `windows` / `windows-core` link through `windows-targets` import
  libraries on both gnu and msvc (no Windows SDK needed); krilla and ttf-parser are pure Rust; no linker arguments,
  no `build.rs` changes. `Matrix3x2::rotation` links `d2d1.dll` itself on both.
- Locally: `tools/gates.sh` (clippy for the host and the Windows gnu target, `cargo test --workspace`) — the D2D and
  command-list tests run on this PC's gnu build. CI: the Windows test job (`windows-latest`, host msvc) builds and runs
  the same tests, and the release job builds msvc (`.github/workflows/ci.yml` ~l.143). Each unit with Windows code
  checks its CI run's Windows job green before it reports done.
- The D2D tests use WARP (`D3D_DRIVER_TYPE_WARP`), present on Windows Server runners; if the device cannot be made the
  test fails with that message (it is a precondition of the feature, not a skip). Tests never call WinRT printing
  (§4.1 seam) and never show a window.
- Tests that are Windows-only are `#[cfg(windows)]`; the pure functions of `modernprint.rs` and `pagesetup_win.rs`
  (`ticket_device`, `page_list`, `placement`, the margin-edit parser) use no Windows types and sit outside
  `cfg(windows)` (a `printmath` submodule of `printout.rs`), so they are tested on all three platforms.

## 5. What stays, what goes

- **Goes (Windows)**:
  - from `print_ui.rs`: the egui print dialog (`print_dialog_ui`, `PrintDlg`, `dialog_gate`, the printer list and
    «Свойства...») and the egui page setup — both `cfg(not(windows))`;
  - from `printstatus.rs`: the GDI abort procedure, the per-thread job state, its own message pump, the frame
    disabling and the printer / port rows (the window itself stays, reworked, §4.6); its non-Windows stub (the CUPS
    `spool::print` loses its unused `status` parameter);
  - from `spool.rs`: the GDI job (`print`, `GdiSink`, `feed_pages` / `PageSink` if no non-Windows caller needs them),
    the DEVMODE stores (`JOB_DM`, `SESSION_DM`, `forget_properties`, `end_properties`, `chosen_portrait`), the
    «Свойства...» worker (`properties_start`, `properties`, `PROPS_BUSY`, `claim`, `place_next_dialog`, `place_hook`,
    `driver_dialog_pos`); `print_ui`'s `chosen_orientation` / `with_driver_orientation` become `None` on Windows;
  - `sysdlg`'s centring hook (`wants_centring`, `centre`) and its tests (its only user was the GDI job).
- **Goes (all)**: `pdf.rs`; `PDF_ENTRY` and its `print_run` branch; `Device.stock_t` and `Layer.bitmap` (U7); the
  slice raster code of `printout.rs` that moved into `rasterise` (§2.1, U2).
- **Stays**: `PageSetup` and its store keys, `Device`, `page_queue`, `osc_plan`, `paged_tops`, the header / footer
  code, `render_page`, `ink_rect`, our preview UI, `AppPtr` (moved to `printq.rs`), the Windows printer queries in
  `spool.rs`, the CUPS helpers, the Linux / macOS dialogs, `sysdlg::Job::Outside` (renamed from `Job::Print`).
- **Tests to rewrite**: `spool::tests::a_job_makes_each_page_between_its_begin_and_its_end` (non-Windows, Scene);
  `cups_margins_from_the_ppd` (the `cm /Im0 Do` assertion becomes "the page content sits on the printable area");
  `pdf::tests` → `pdfout` tests; the print_ui tests that drive the egui dialog or page setup become
  `cfg(not(windows))`, the «Файл PDF…» ones become «Сохранить в PDF…» tests; the driver-dialog and centring tests
  and the #307 job-loop tests go with their code, the #262 status-window tests are rewritten for the non-modal window
  (the CUPS ones stay); tests reading
  `stock_t` change to T = 12; printout tests that inspect pixels keep working through `render_page` (the raster target
  keeps today's look). Each implementer lists the tests it changes.

## 6. Verification

- **UNIT (all platforms)**: `Recorder` tests — a synthetic record's oscillogram page records one stroke per channel
  run (no 1×1 rect fills), its header as glyph runs whose `text` spells the header, the frame round R, the clip R; a
  diagram page with a translucent region records one `fill_poly` with alpha; text x positions equal the galley's; the
  em and baseline formula against egui's own raster on DejaVu and on the em-sized Tahoma.
- **UNIT (all)**: PDF — parse our output with flate2 only (inflate every stream): the page count, no
  `/Subtype /Image`, a `/ToUnicode` stream mapping the header's Cyrillic code points, `TJ` / `Tj` and path operators.
- **UNIT (all)**: the raster target equals today's `render_page` within a tolerance on a synthetic record's
  oscillogram page at a client width of 1700 pt and on a diagram page (guards §2.6); `preview_pixels` is shared.
- **UNIT (Windows: gnu locally, msvc on CI)**: `d2d.rs` — the sink's calls for a hand-built call sequence and for a
  walked synthetic page, recorded into a command list and streamed into a logging `ID2D1CommandSink` (as
  `try/d2d-try/src/bin/sink.rs`): every glyph run carries a description whose text is the run's, transforms compose
  the placement (a non-zero imageable origin), opacity and clips arrive; a WARP replay into a D2D bitmap puts text ink
  where the run's x says. Pure functions: `ticket_device` (non-zero imageable origin, DpiX ≠ DpiY), `page_list`,
  `placement`, the page-setup margins / orientation round trip, the margin-edit parser.
- **VM (ours only, Hyper-V clone)**: the U1 spike (done, §9); U7's run: a synthetic 10-page job (oscillogram slices +
  four diagrams) through the modern window to Microsoft Print to PDF with a custom page range and two toggles changed
  (the preview's page count follows the toggles); the PDF copied out: text extracts, no page-sized image, only the
  range's pages; a second job cancelled from our status window (a 0-byte file, `Canceled`, the window gone); a printer
  change in the window while the preview loads (no stale page count, no page left loading); the
  same job from today's build for size and time; «Сохранить в PDF…» output compared; the Microsoft XPS Document
  Writer's imageable rect looked at (Print to PDF very likely reports zero margins, so the placement offset is covered
  by the unit test). U8's miniature screenshots at 100 % and 150 %, and the no-printer message (Print to PDF removed in
  a clone).
- **NOT**: copies and collation (neither Microsoft Print to PDF nor the XPS Document Writer offers copies, U1; they
  are the ticket's, done by the print system); real printers (hardware); Windows 10 (the clones are Windows 11); a
  machine without D3D11 hardware (WARP is what the clone and the tests use anyway).

## 7. Units and order

Each unit one implementer, its own branch, the test written first. Each unit that makes a deliberate change writes
its own IMPROVEMENTS.md entry (workflow.md); U9 checks them together.

| # | Unit | Model | Files | Test first |
|---|---|---|---|---|
| U1 | **Spike: the modern window in a clone** (a throwaway branch of ours, never merged) — **done, go** (§9) | most capable | `print_ui.rs` / a scratch `modernprint.rs` on that branch: Command::Print replaced outright by the modern window, one page drawn by a minimal D2D sink | VM via `hyperv.ps1 run u` and its keys (Ctrl+P; the window's keyboard to toggle and print; the save dialog's file name and Enter; SHOT); a trace file (as `FV_SOFTLOG`) pulled back. Records §9's list. **If it fails, stop and go back to the user** (answer 5) |
| U2 | Scene plumbing, raster target, `preview_pixels` (§2.1, §2.6, §3) | standard | `raster.rs`, `scene.rs`, `printout.rs`, `print_ui.rs` (preview callers), `spool.rs` (non-Windows make type) | raster target = today's `render_page` at 1700 pt client width; a page's layers / scales / clips; existing printout tests green |
| U3 | Vector mode in painters (§2.2) | standard | `lanes.rs`, `diagram_ui.rs`, `scene.rs` (`Poly`), `raster.rs` (`Poly` callback) | one `PathShape` per run, point count ≤ 4 × device columns, #170 / #243 run rules; screen painting unchanged |
| U4 | Walker + Recorder (§2.3) | most capable | `vector.rs`, `Cargo.toml` (ttf-parser) | header glyph runs: faces, x, em, baseline against egui's raster (DejaVu and em-sized Tahoma) |
| U5 | krilla PDF back end, «Сохранить в PDF…» on all platforms, CUPS (§2.5, §4.7) | standard | `pdfout.rs`, `spool.rs`, `pdf.rs` deleted, `print_ui.rs`, `app.rs`, `ribbon.rs`, `Cargo.toml` | no image XObject and ToUnicode Cyrillic on a 2-page job |
| U6 | Direct2D back end (§2.4) | standard | `d2d.rs`, `Cargo.toml` (`windows` features, `windows-core`) | the command-list logger: description text per run, composed placement; WARP replay ink |
| U7 | Modern print window, print queue, job generations, status window; `stock_t` and `Layer.bitmap` removed (§4.1–4.6, §2.1) | most capable | `modernprint.rs`, `printq.rs`, `printstatus.rs` (reworked), `printout.rs` (`printmath`, `stock_t`), `raster.rs` / `scene.rs` (`bitmap`), `minsize.rs` (the message), `app.rs` (`IN_FRAME`, `on_exit`), `print_ui.rs`, `sysdlg.rs`, `softrun.rs` (`IN_FRAME`), `spool.rs`, the deletions of §5; its IMPROVEMENTS.md entries (§8) | `ticket_device` / `page_list` / `placement` as pure functions; the generation rule (a stale paginate never replaces a newer job; a page is made from the newest complete job); the queue's timeout and cleared-pointer paths; the status window's cancel flag; VM run (§6) |
| U8 | System page setup (§4.8) | standard | `pagesetup_win.rs`, `printout.rs` (`printmath`: the margin-edit parser), `print_ui.rs` | margins / orientation round trip and the margin-edit parser as pure functions; VM: the miniature, the no-printer box |
| U9 | VM verification, measurements, IMPROVEMENTS.md check (§6, §8) | standard | docs | §6's VM checks (custom range applied by us, cancel from our status window, printer change during the preview; copies NOT); size / time of a 10-page job against today; msvc release size |

Order:
1. U1 ∥ U2 ∥ U8 (U2 and U8 do not depend on the spike; U8 uses `AppPtr` where it is, `render_page` at 110 dpi and the
   `preview_pixels` that U2 extracts — U8 rebases on U2 for it; U1 and U8 each take one clone).
2. U3 ∥ U4 (on U2).
3. U5 ∥ U6 (on U4's `Sink` and `GlyphRun`; U6 only after U1 passed; its first test drives the sink directly).
4. U7 (on U1's records — the spike passed 2026-12-02 — and U6).
5. U9.

## 8. Deliberate changes (IMPROVEMENTS.md entries)

- Printing is vector on every path (was one bitmap per page; the oscillogram slice a 136-ppi bitmap stretched):
  smooth lines and real text on paper and in PDFs. (U5 / U7)
- Windows: the system print window with a live preview and our five toggles, replacing our egui copy of a print
  dialog (no «Свойства...» button of ours: the driver's options are inside the window). (U7)
- Windows: the system page setup with our page in its sample; a message box when no printer is installed. (U8)
- «Сохранить в PDF…» as a command on all platforms (was a printer-list entry). (U5)
- Windows: the printing status window is non-modal and shows the document, the page being made and «Отмена» (the
  system window closes at Print and shows no progress; our frame is no longer disabled while the pages are made). (U7)
- Page 1's header pitch is T = 12 on every page and platform (was measured from the printer DC's stock font on
  Windows). (U7)

## 9. Decided / guessed / open

**Decided by the maintainer**: the user's answers 1–5 and 6′ below and the approval's answer 7 (Q7: printer button
and paper greyed); the controller's rulings (a) no printer → a message box, (b) «Сохранить в PDF…» on all platforms and
no «Файл PDF…» entry, (c) design for Q7's recommended answer, (d) gnu and msvc both built and tested.

**Designer's decisions** (the builder follows them unless the maintainer overrides): Direct2D back end with glyph runs
on our own font bytes and their Unicode descriptions; krilla text on our own bytes; vector scenes for print, raster
scenes with today's oversample for the three previews, one shared display path; waveform decimation per device column;
no callback touches `App` (print queue, `AppPtr` only on the UI thread outside frames); job generations; Paginate /
MakePage answer from the queue, MakeDocument blocks; the window's orientation not written back; ticks written back on
every change; page ranges applied by us, copies by the print system; one job at a time; T = 12.

**Settled on this PC (2026-12-02)**: the `windows` features' size and build cost; DirectWrite and krilla take the
app's modified font bytes; glyph runs follow our positions; the glyph-run description is recorded in the command
list; transforms compose as designed; command-list replay is exact; the thin-line question (§2.6, measured).

**Settled by the U1 clone spike (2026-12-02, go; `m073/print-u1/report.md`, Windows 11 build 26300, software runner,
release gnu build)**:
- the window opens for our unpackaged exe (an ApplicationFrameWindow titled "<task title> - Print"); `IsSupported`,
  `GetForWindow`, `IsMethodPresent(CreateToggleOption)` and `IDWriteFactory5` all available; the toggles sit in the
  main options column in our order (§4.2);
- threads: nothing on the UI thread; `CreatePrintTask` / `SetSource` / `InvalidatePreview` return at once; callbacks
  overlap (§4.3, §4.5); the frame is disabled while the window is up and enabled during `MakeDocument` (§4.2);
- `ShowPrintUIForWindowAsync` completes `true` once a task exists, `0x80070015` without one; the task's `Completed`:
  `Canceled` (Cancel / Esc / ×), `Submitted`, `Failed` (§4.2);
- preview: the target only through `GetPackageTarget(ID_PREVIEWPACKAGETARGET_DXGI)`; uploaded pixels at DIPs × dpi / 96
  are pixel-exact; `desired` = `0xFFFF_FFFF` first after each `Paginate`; answers after the callback returned are
  accepted; an `E_FAIL` leaves «Loading preview» (§4.3);
- `ID2D1PrintControl` with in-memory fonts and glyph-run descriptions → Microsoft Print to PDF: every run's text
  extracts (Cyrillic, the rotated label), no image, our own glyphs embedded as subsets with ToUnicode; through the XPS
  writer every `Glyphs` has `UnicodeString`; without the description, none (§2.4);
- `GetPageDescription` values for Print to PDF and the XPS writer (whole-sheet imageable rect, 600 dpi: the placement
  offset is tested by unit test only); paper / orientation / printer changes re-paginate by themselves (§4.3);
- the custom range reaches us but is not applied by Windows (§4.3); copies are not offered by either driver (§6);
- cancel: `IPrintDocumentPackageTarget::Cancel()` works as §4.6 says; Windows shows no progress or cancel after Print
  (→ answer 6′);
- the software runner's UI thread is the main STA.

**Not measured**: the eframe GPU runner's apartment (same viewport as the software runner); real printers and their
own UIs; Windows 10.

**Guessed, settled while building**: the miniature's legibility at the sample's size (U8, clone).

### Open questions for the maintainer

None. Q7 was answered with the approval (printer button and paper greyed: the design as written).

## The user's answers (2026-12-01, the decisions record)

1. PDF library: **krilla**.
2. «Предварительный просмотр» / «Параметры страницы» buttons in the dialog — the user asked instead: can the **system
   window show the print area / pages beforehand**? If it can, implement it. The controller's ruling: investigate the
   modern Windows 10/11 print window (Windows.Graphics.Printing PrintManager through IPrintManagerInterop for an HWND,
   live page preview, custom options for the five «Диаграмма» checkboxes, pages rendered through Direct2D / the XPS
   print path); if it works, it is the Windows print path. Either way the system Page Setup's sample picture draws
   our page in miniature (PSD paint hook).
3. Page setup on Windows: **the system's PageSetupDlg** (with the miniature above).
4. **Keep «Сохранить в PDF…»** as a separate command; the user may later say how to improve it.
5. (Q5, ~15:51) **The modern print window only** — no PrintDlgEx fallback (the GDI back end and the PrintDlgEx unit
   drop out unless the modern window's spike fails; then come back to the user).
6. (Q6) **Our printing status window goes** on Windows (the system shows its own progress). *Superseded by 6′.*

6′. (2026-12-02, «Варіант Б», after the U1 spike showed that the system window closes as soon as Print is accepted and
   Windows shows no progress and no cancel) **Ours keeps a small non-modal status window on Windows**: the page being
   made and a «Отмена» that calls the package target's `Cancel`.

Controller's rulings (2026-12-02): (a) no printer installed → the page setup shows a message box saying a printer is
needed, no egui fallback; (b) «Сохранить в PDF…» is one command on all three platforms (krilla), and the Linux /
macOS print dialog drops its «Файл PDF…» entry; (c) Q7 stays with the user, the design follows the recommended answer
and notes the alternative's cost; (d) the design says how the new code builds and is tested on gnu (local) and msvc
(CI).

## Deviations recorded while building (2026-12-02 / 12-03)

- **Direct2D prints on the WARP device only** (print-u6 review): the same output as the tests, no device loss to
  recover from (§2.4 had a hardware device with a WARP fallback).
- **epaint 0.29 strokes rects, circles and ellipses outside the shape** (print-u4 / print-u5): the walker grows them by
  half the width and the back ends stroke centred; paths, segments and beziers are centred (§2.3 said rect strokes
  are centred).
- **`FontBytes` is a struct** (the face bytes plus the font families and tweaks the walker needs), not a type alias;
  **`Layer` gained `size`**; `Layer.bitmap` existed only until U7 removed the 136-ppi slice; the frame round R is four
  one-device-pixel fills; **`pdfout::Writer::finish` returns a `Result`** (krilla's serialisation can fail).
- **The print window's preview, our preview and the page-setup sample are anti-aliased** (#334, the user's decision of
  2026-12-03): laid out at max(110 dpi, the shown dpi), pens at least one layout pixel (the user chose the light,
  true-proportion look), supersampled only as much as the shown size needs, area-averaged; our preview keeps the
  laid-out sheet and only re-averages on a resize.
- **Microsoft Print to PDF's XPS→PDF converter rasterizes a stroked path** whose join turns back sharper than its miter
  limit allows (> ~168.5° at the default 10; round joins too) **when the stroke is ≥ ~5 units wide in the path's own
  coordinates** (#335, found by bisecting XPS pages; nothing found on the web). Our lanes were drawn in 600-dpi device
  units (~7.45 wide), so dense waveforms became 300-dpi images. A polyline of three or more points is now stroked one
  unit wide in units of its own width (points divided by the width, drawn under the page transform scaled by it): the
  same geometry on paper; SYNTH192's 28-page job 34.4 MB → 658 KB, no images.
- «Сохранить в PDF…» first asks for a page range and a paper (#336, the user's decision of 2026-12-03).

## History of decisions

- 2026-11-30 / 12-01, first draft: vector printing through comdlg32 **PrintDlgEx** with our five checkboxes in an
  in-memory lower template and an `IPrintDialogCallback`; a **GDI back end** on the printer DC (`ExtTextOutW` with our
  `lpDx`, translucency by `AlphaBlend` through a clip path, checked in `try/gdi-try`); our page setup and status window
  kept; krilla vs pdf-writer measured (`try/krilla-try`, `try/pw-try`).
- 12-01 ~15:55, answers 1–4: krilla; investigate the modern print window; the system PageSetupDlg; keep «Сохранить в
  PDF…».
- 12-01 ~16:00: the modern window found reachable from an unpackaged windows-gnu exe (`try/pm-try`); recommended
  with PrintDlgEx as a fallback.
- 12-01, answers 5–6: the modern window only, our status window gone. PrintDlgEx, its template and callback, the GDI
  back end and the «Свойства...» worker left the design.
- 12-02, consolidation: one body; the headless Direct2D / DirectWrite trial and the size measure; pages made on the UI
  thread through `AppPtr` (a snapshot independent of `App` is not realistic).
- 12-02, after the builder's read: the raster target keeps today's oversample (thin lines and text measured to be lost
  otherwise); one display path for the three previews; glyph-run descriptions for D2D text; no callback touches `App`
  (print queue); `Job::Outside`; the miniature's message sequence; MakePage / MakeDocument pinned; interfaces pinned
  (§3); `stock_t` dropped; rulings (a)–(d) applied.
- 12-02, after the U1 spike (go) and U2: answer 6′ (a non-modal status window of ours with «Отмена»); job generations
  for the unserialised callbacks; `InvalidatePreview` only for our toggles; the preview target through
  `GetPackageTarget` with our own GUID constant, one per task; ShowPrintUI's completion means "task created"; Paginate /
  MakePage post and return, MakeDocument blocks; MakePage uploads pixels; the custom range applied by us; copies NOT
  testable with the PDF / XPS drivers; U2's `Layer.size` / `Layer.bitmap` and the four-rect frame accepted;
  `stock_t` moved to U7.

## Answers for the builder

Point → answer. "Holds" means the point was right and the body now says what it proposes (section given).

**A1 Thin lines and text below 1 px a point.** Holds. Checked: epaint 0.29 `stroke_path` fades a thin line only when
feathering > 0 (tessellator.rs ~l.942); `px_snap` (oscgeom.rs ~l.853) puts a stroke whose width rounds to 0 px on a
pixel boundary. Measured (`try/thin-try`): twelve 1-pt lines at 0.3 / 0.49 / 0.7 px a point hit 7 / 8 / 13 rows —
lost in a beat pattern rather than on every row — and 11-pt text is 4 / 6 / 10 px high. Answer: the raster target with
per-layer oversample at capture and `shrink_ink` in `rasterise` (§2.6, §3); MakePage and the miniature go through the
110-dpi sheet and the shared `preview_pixels`; U2's test uses a 1700-pt client width.

**A2 Direct2D text needs its Unicode.** Holds as a risk; the body uses `ID2D1DeviceContext::DrawGlyphRun` with a
`DWRITE_GLYPH_RUN_DESCRIPTION` (§2.4). Checked (`try/d2d-try/src/bin/sink.rs`): the description is recorded in the
command list and streamed out intact; a run without one has none. Whether the print control turns it into XPS
`UnicodeString` and PDF text is U1's. Degrees: confirmed (`Matrix3x2::rotation` calls `D2D1MakeRotateMatrix`,
windows 0.58 extensions/Foundation/Numerics/Matrix3x2.rs); composition with the page transform measured. krilla's
rotation in degrees noted (§2.5).

**A3 Off-thread callbacks; events touching `App`.** Holds (and the U1 spike measured it: no callback or event ever
arrived on the UI thread, and Paginate / MakePage overlapped — §4.5). Checked: windows-implement 0.58 lib.rs ~l.241 answers
`IAgileObject`; the WinRT delegates do too (windows 0.58 Foundation mod.rs) and `TypedEventHandler::new` requires
`Send` (~l.3081). Answer: §4.5 — the shared `PrintRequest`, the process-wide print queue drained on `WM_APP + 0x52` to
`minsize::frame()`, 30 s timeouts, inline only on the UI thread, `Mutex` state, the queue runner never calls the print
system.

**A4 `AppPtr` lifetime; `Job::Task` inside a frame.** Holds. Checked: `sysdlg::pick` sets `in_frame_ok` for everything
but `Job::Print` (sysdlg.rs ~l.377). Answer: `Job::Outside` (§3) for the print window and the page setup; the pointer
in a static cleared in `on_exit` / `WM_DESTROY`; `IN_FRAME` around `App::update` in both runners (§4.5). U8 needs
`App` and uses `AppPtr` where it is (§4.8, §7).

**A5 The miniature.** Holds in every sub-point. Answer §4.8: FULLPAGERECT / MARGINRECT recorded with FALSE, the sheet
painted at GREEKTEXTRECT into the full-page rect with the margin frame redrawn, TRUE; margins from `edt4`–`edt7` with
the rect proportions as fallback; laid out at 110 dpi and shrunk; cached; movable `HGLOBAL` and freeing; no printer →
message box (ruling (a), no egui fallback); Q7 designed for the recommended answer (ruling (c)).

**A6 Sheet offset, MakeDocument's device, DpiX ≠ DpiY.** Holds. Answer: `Placement` (§2.4, §3) with a unit test at a
non-zero imageable origin (§6); MakeDocument rebuilds the `Device` from its own options (§4.3); DpiX for widths and the
diagram scale, geometry in DIPs (§4.3).

**A7 What MakePage draws.** Holds. Answer §4.3: `preview = false`; the last Paginate's job with `dev` replaced;
`0xFFFF_FFFF` means page 1 (our constant: not in `windows` 0.58); monitor dpi for the texture; 1-based pages; a white
sheet without ticks.

**A8 Text metrics; the fallback chain; colours.** Holds. Checked epaint 0.29 fonts.rs ~l.782–793 and font.rs
~l.95–125: the height factor is applied before rounding. Answer §2.3: epaint's arithmetic copied verbatim and tested on
DejaVu and the em-sized Tahoma; the whole family list (egui's defaults after ours), the replacement glyph with the
original char kept; the colour order.

**A9 Interfaces.** Holds. Pinned in §3: `FaceKey` + `FontBytes`, the `Sink` signatures and units, `GlyphRun` with its
text, `Scene` / `Layer` with `crisp` stored per layer (not read from the thread-local in `rasterise`), the vector switch
only inside `page_scene`, `page_scene`'s target, `capture_diagram`, `Poly`'s callback rect and `rasterise` handling the
callback primitive.

**A10 The window up; a task that never completes; Windows versions.** Holds. Answer §4.2 (frame usable: documents by
serial, Print refused, Page setup and Save PDF allowed; the async operation's false / error clears the task) and §4.1
(the probes in `print_open`).

**U1 harness.** The spike is a throwaway branch of ours with Command::Print replaced outright (no switch), so `run u`
and its keys drive it; the trace file is pulled back (§7). The extra records are in §9. `GetForWindow` takes
`minsize::frame()`; the apartment: drag and drop is on in the viewport both runners use (main.rs ~l.494, softrun via
`egui_winit::create_window`); U1 measured the software runner's UI thread as the main STA.

**U2.** Raster target and the `crisp` / vector-switch scope: §2.1, §2.6, §3. `stock_t`: dropped, T = 12 everywhere,
listed as a deliberate change (§2.1, §8) — moved from U2 to U7 on 2026-12-02 (U2 changes nothing visible), with its
IMPROVEMENTS.md entry. The preview / print
difference of diagram pages is explicit in §2.1. Memory: vector layers drop context and textures; scenes are walked
and dropped (§2.1).

**U3.** Kept to §2.2's table; the separators need no lifting since the raster target oversamples; the decimation keeps
`polyline_runs`' #170 / #243 rules (§2.2).

**U4.** `RectShape` strokes centred, textured / blurred rects to `image`, `ColorMode::UV` → first colour + debug
assert, same-colour triangles merged, `ttf-parser` a direct dependency in U4's files (§2.3, §4.9, §7).

**U5.** Pages streamed into the `Writer`, the PDF made before the save dialog (§2.5, §4.7); `Command::SavePdf` in the
bar-position list, `Icon::Save`, the QAT row (§4.7). Answer 4's scope: ruling (b), all platforms, entry removed.

**U6.** Glyph-run description, degrees, composed transforms, offset (§2.4); explicit miter limit, dashes in multiples
of the width (§2.4); gnu locally and msvc on CI, size figures are gnu (§4.9, §4.10); `windows-core` a direct
dependency (§4.9).

**U7.** Points 3, 4, 6, 7, 10 as above; page ranges: all pages and a custom set, current page not offered; duplex
listed among the displayed options (§4.2); the `cfg(test)` seam (§4.1); the centring hook and its tests go, the
non-frame variant stays as `Job::Outside` (§3, §5).

**U8.** Point 5, Q7 (designed for the recommended answer, alternative's cost in §4.8), `AppPtr` (§4.8).

**U9.** The offset is covered by the unit test, the XPS writer looked at in the clone (§6). IMPROVEMENTS.md: each unit
writes its own entry, U9 checks them (§7, §8).

**C Ordering.** Accepted: U8 on `AppPtr` where it is and on U2's `preview_pixels` (rebase); U6 needs only §3's `Sink` /
`GlyphRun` and U1; the answers U7 needs (points 3, 4, 7) are in the body now, so U1 measures what U7 needs; the raster
target is U2's (§7).

**D Against the user's answers.** Answer 4's scope settled by ruling (b). The orientation not written back stays a
designer's decision, mentioned to the user with Q7.

## The maintainer's approval (2026-12-02)

«Затверджую дизайн, 7 — неактивні, 8 — розширюй»: the design is approved; Q7 — in the system page setup the printer
button and the paper choice are greyed (margins and orientation only, as designed); 8 (not a print question: #321's
code page offer) — a `.set` keeps UTF-8 / KOI8-R too, filed separately.
