# Display scaling of the work area and the channel-area scale (#155, #354)

Status: **approved by the maintainer on 2026-12-10** («Затверджую, починай»).

## Intent (the maintainer's words, translated)

- 2026-11-01 (#155): "With display scaling above 100 % the graph is not scaled according to the OS settings, while the
  ribbon and the rest of the UI are." Decided then: scale the graph with the OS on purpose (until then it was drawn
  in device pixels at any scaling).
- 2026-12-09: "I run Windows at 165 %; I don't want the text in the channel area to be very small." (The layout's
  unit h already moved the channel header, rows, markers, ruler labels and ticks to the chrome's scaling.)
- 2026-12-10: line widths of the curves and the grid scale with the display; the ribbon's item 35, the channel-area
  interface scale drop-down (#354), is built together with #155; item 35 grows only the furniture — the time scale
  stays (Q1).

## Goals

1. The channel area and the diagram panes follow the display scaling on screen: text, markers, strokes, tables,
   legends, hit tolerances, lane heights; the docking chrome and the merge bar get their raw lengths scaled.
2. Item 35: a user scale of the channel area only (75 / 100 / 125 / 150 / 175 / 200 %), on top of the display scaling,
   persisted.
3. Printing does not change because of this work.

## Non-goals

- Switching egui to `pixels_per_point` ≠ 1 (one point per device pixel stays; §1).
- Scaling the diagrams by item 35 (channel area only).
- Dialogs and the Quick-analysis sheet (they follow the dialog-unit grid already; the sheet's bar is measured constant
  on purpose).
- Making diagram printing independent of the system DPI (it reads it on purpose today; a separate issue if wanted).

## Constraints (binding)

- Print: the oscillogram slice is painted inside `dpi::with_dpi(96, …)`, which also resets the item-35 zoom to 1.0;
  the print plan's width no longer depends on whether the screen shows a vertical scroll bar (§3.4). Diagram print arms
  (`print_s().is_some()`) never read the display scale through the new helpers. Tests: a channel page identical at DPI
  1.0 / 1.65 and zoom 1.0 / 2.0 with a drawn view; each diagram page identical before / after this work at a given DPI
  and identical at zoom 1.0 / 2.0.
- Copy pictures (view and diagram) follow what the screen shows, display scale and item 35 included (what you see is
  what you copy); tested.
- Sizes here are at 100 %.
- Performance: a synthetic record of 1 000 000 samples × 16 channels (made by a small generator through the fvb-core
  writer, not committed) keeps today's frame time (measured with `FV_FRAME_BENCH`, release, before / after).

## 1. The model

Web findings: egui's own scaling is `pixels_per_point` with an app zoom on top
([egui-winit](https://doc.servo.org/egui_winit/fn.pixels_per_point.html)); strokes are points snapped by epaint
([epaint `Stroke`](https://docs.rs/epaint/latest/src/epaint/stroke.rs.html)); the common advice is not to fight
`pixels_per_point` by hand
([users.rust-lang.org](https://users.rust-lang.org/t/using-egui-how-to-control-the-size-of-a-window-on-a-pixel-basis/128208)).
CASTOR keeps one point per device pixel and scales its own sizes through `dpi::s` (whole pixels), so:

- **Display scale** `k()` (unchanged) and `s(v)` = `round(v·k)` (whole pixels; `v` itself when k = 1).
- **Work-area scale** for the channel area: `zs(v)` = `v` when `k·zoom == 1`, else `round(v·k·zoom)` (one rounding);
  `zfont(px)` likewise for fonts; `zhalf` if needed. `zoom` is the item-35 factor: its source of truth is an `App` field
  (like `y_analog`); a thread-local mirrors it through one setter called at start-up and on change; `App::new()` keeps
  1.0 (tests never read the stored value); tests use a `with_zoom(z, …)` guard. `with_dpi(96, …)` resets it to 1.0.
- **Diagrams** use `ds(v)` = `v` when `print_s().is_some()`, else `s(v)` — one helper for every screen size in
  `diagram_ui` / `diagram`, so the print arm never reads the display scale.
- **Line widths are whole pixels**: 1 / 2 / 2 / 2 / 2 at 100 / 150 / 165 / 175 / 200 % (and 3 at k·zoom ≥ 2.5) for
  the channel area (`zs(1)`) and the diagrams (`ds(1)`). **Chrome hairlines stay 1 px** (ribbon, docking frames, MDI
  frame); only chrome lengths scale.
- Scroll bars and hot arrows already follow the display (system metric / `k`) and never take item 35; the v-bar floor
  quirk stays.

## 2. Curves and other drawn lines

- **Curves** (`draw_series`: record, computed, group and merged lanes): keep `aliased_runs` (one run per column, crisp)
  and widen each run to a square pen of `w = zs(1)`: `[x, x+w) × [y0, y1+w)`, offset by `−⌊(w−1)/2⌋` — the same mesh of
  rectangles, no tessellator, the same cost, crisp at every scale. (Reading stays O(visible samples), emitting
  O(columns).) The threshold for anything works on device pixels (`zs × pixels_per_point`; off Windows ppp ≠ 1).
- **Pasted analog curve** (`Shape::line`, already anti-aliased): width `zs(1)`.
- **Discrete bars**: transition ticks and run-end widths through `zs`.
- **Sample marks**: size `zs(4)`, shown while `25·f ≥ zs(4)` (so they never merge into a blob at a large zoom). (Since #625
  solid dots, smaller: the last entry of the log.)
- **Zero line, grid, separators, visor lines, trigger line (dashed, dash scaled), band lines, comment strokes (3 →
  `zs(3)`)**: `zs` widths.

## 3. Item 35 — the channel-area scale

### 3.1 What it scales
The channel area only: lane header (fonts, rows, markers, chips, panel minimum), lane base height and limits, discrete
rows, ruler (height, fonts, tick lengths, label stride), the difference band, line widths (§2), visor lines and badges,
comments / marks (geometry, font, `REACH`), sample marks, hit and drag tolerances, the lane clip margins and
`value_y`'s margins together with the hit tests that share them, the pasted-channel icons, the lane hover value box and
the comment info window. Not: record tabs, status bar, tooltips, ribbon (chrome — display scale only).

### 3.2 Time scale (Q1)
Pixels per sample do not change. The ruler keeps its 25 px tick pitch (it *is* the time scale: tick i = sample
`first + i·⌊1/f⌋`); tick lengths scale; the **label stride** grows: the smallest power-of-two multiple of 4 with
`25·stride ≥` the widest label (at `zfont`) plus a gap. The grid (`grid_xs` = labelled ticks) thins with it on screen;
print keeps stride 4 under `with_dpi`. Horizontal zoom stays with buttons 34 / 37.

Since 0.12.0 ([#645](https://github.com/dmytrobsp/fastview-rea/issues/645)) there is no fixed pitch and no stride: a step is
a round time, and its labels stand at least 70 pixels at 100 % apart, times the area's scale (`ruler.rs`).

### 3.3 Heights
`y_analog`, Alt+wheel limits, the per-lane factors and their clamp, `View/YAnalogSize` and `.set` stay in **100 %
units**; `lane_layout` scales once: `h = max(zs(lane_base_h(..)), lane_need)`, `digital_row_h = zs(47)`. So at 165 %
every lane is 1.65× taller than today (noted in IMPROVEMENTS.md: a user who raised the lane height to compensate may
lower it again). The vertical bar's line step (100) and the wheel notch (120) scale with `zs` (a notch moves the same
share of a lane).

### 3.4 Changing the scale with a record open
Keep the top lane anchored (rescale the vertical offset), clamp `first` (`max_first`), cancel open rename / level edit
boxes and drags, recompute any cached lane tops. The print plan takes the view's client width **without** the vertical
bar, so a bar appearing because the lanes grew does not change a printed page.

### 3.5 UI and storage
The drop-down (ribbon item 35) opens a `popmenu` with radio marks under the field: 75 / 100 / 125 / 150 / 175 / 200 %;
the field shows the current value; a new `Command::AreaScale(u16)`; i18n keys; a keytip only if the ribbon keytips
issue (#360) lands — none now. Stored as `View/AreaScale` (default 100) through the same settings path as
`YAnalogSize`; **not** in `.set` files. The ribbon tests that pin 35 as disabled change. The window dump gains
`FV_WINDOW_ZOOM`.

## 4. The diagram panes and the chrome

- **Diagrams** (screen arm only, through `ds`): `font()` → `dpi::font(11)`; `text_h = ds(13)`; margins, the client
  shrink, legend band, table rows and columns, the zoom gate, strokes, cursor markers, arrowheads, dotted rings
  (dash scaled), angle labels, the Umax / Imax header, the frequency geometry. The plane grid cell already follows the
  display (`dpi/5`) — not scaled again; the zoom-in limit and zoom-reset thresholds (400 / 800 px) and the 120 px table
  floor scale by `k` on screen (print keeps `800·s`). Already scaled and left alone: the side toolbar (`img`), the
  plane scroll bars, the property grid's row height and base units.
- **Chrome** (lengths through `s`, hairlines 1 px): tab strip, tabbed-group frames, dividers and grips, smart-dock
  markers, drop preview, the MDI frame and splitter (`mdi.rs` `SPLIT`, `ZONE`; `views.rs::doc_group_ui` margins and
  strip), the merge bar layout, brushes under the ribbon / merge bar. Bugs fixed on the way: the floating pane's grab
  offset (assumes a 20 px caption) and the merge bar's stored close rectangle (does not match where it is drawn).

## 5. Inventory

An inventory of 2026-12-10 listed about a hundred raw sizes; the builder's read found some already scaled (above).
Each unit re-inventories its own files (numeric literals in painting / hit-testing code), marks each "already scaled"
or "raw → converted" or "kept (why)", and lists them in its report.

## 6. Verification

- Unit tests: `zs` / `zfont` rounding and the `with_dpi` / `with_zoom` resets; each scaled size at DPI 1.0 / 1.25 /
  1.65 / 2.0 and zoom 1.0 / 2.0; line widths whole pixels; hit tests at 165 % and zoom 1.5; the ruler stride; heights in
  100 % units (`.set` and settings unchanged); item 35 persisted and its command; the scale change keeps the top lane;
  print pages per the Constraints; copy pictures follow the screen.
- Performance before / after (§Constraints), reported.
- Window dumps (main window with the four diagrams) at 100 % and 165 %, zoom 100 % and 150 %.
- The maintainer looks at the 165 % dumps before the merge.

## 7. Units

| Unit | What | Files |
|---|---|---|
| A1. model + channel area | `zs` / `zfont` / zoom state and guards, `with_dpi` reset; every channel-area size and tolerance; `lane_layout` scaling; the ruler stride; the print-plan width without the bar | dpi.rs, lanes.rs (all but the curve painters), oscgeom.rs (all but `aliased_runs` / `digital_shapes`), laneheader.rs, lanecmd.rs, comments.rs, printout.rs (plan width) |
| A2. item 35 | the drop-down, `Command::AreaScale`, persistence, i18n, ribbon tests, `FV_WINDOW_ZOOM`, the scale-change behaviour of §3.4 | ribbon.rs, ribbon_items.rs, app.rs, persist.rs, i18n files, main.rs (dump only) |
| B. diagrams | §4 diagrams through `ds` | diagram_ui.rs, diagram.rs |
| C. chrome | §4 chrome and the two bugs | views.rs, docking.rs, merge_ui.rs, mdi.rs, main.rs (brushes only) |
| D. curves | §2: `draw_series`, `pasted_analog`, `aliased_runs`, `digital_shapes`, sample marks; the performance report | lanes.rs / oscgeom.rs curve code |

A1, B, C in parallel; A2 after A1's dpi.rs commit (or against a stubbed setter); D after A1.

## 8. The behaviour change, for the pull request (draft)

"The graph and the diagrams follow the display scaling (they were drawn in device pixels at any scaling), and the
channel area has its own scale (ribbon item 35). Lanes are therefore taller at scales above 100 %; a lane height
raised earlier to compensate can be lowered again. Reason: at 150–200 % channel text and lines in device pixels are
too small to read (the maintainer, #155, #354)."

## 9. Decided / guessed / open

Decided (the maintainer): scale on screen with the display; lines scale; item 35 now, channel area only, furniture
only (Q1). Decided by the controller (builder's read): whole-pixel widths, crisp widened runs for curves, chrome
hairlines 1 px, heights stored at 100 %, ruler pitch kept with a growing label stride, print plan width without the
bar, copy pictures follow the screen, dialogs and the Quick-analysis sheet out of scope, the unit split.
Guessed: 75–200 % in steps of 25.

## The builder's read (2026-12-10)

A fresh builder checked the draft against `milestone/0.8.0` at 8a176af: 23 points, all answered above (rounding and
whole-pixel widths; diagram print reads the DPI on purpose; the print plan's width and the scroll bar; copy pictures;
the `ds` helper; the zoom's source of truth; the curve renderer's real cost and the widened-runs answer; the other line
drawers; sample marks; heights' units; storage and UI machinery; scale change with a record open; the dump and the
bench; the ruler pitch; diagram text and thresholds; the stale inventory; chrome hairlines; missing places; hit tests;
the unit split).

## The maintainer's approval (2026-12-10)

The revised design was approved («Затверджую, починай»).

## Deviations recorded while building

- 2026-12-10, unit A1: the print plan's width is the view's width less the scroll bars the view would have **at 100 %**
  (one shared function decides the bars for screen and plan), so a page printed today at 100 % is unchanged and no
  screen bar at another scale or zoom changes it (§3.4 said "without the vertical bar").
- 2026-12-11, unit D: sample marks show while `25·f > zs(4)` (strictly greater: at 100 % exactly today's `f > 0.16`).
- 2026-12-11, unit D: the device-pixel thresholds of §2 use `zs` only; off Windows (egui's `pixels_per_point` ≠ 1, e.g.
  1.25 / 1.5 on Linux) a `zs(1)` pen is not a whole number of device pixels — as before this work; a follow-up issue.
- 2026-12-11, the maintainer (after the 165 % ruler screenshots), **replacing Q1**: the time axis scales too. The
  horizontal scale (pixels per sample) and the ruler's tick pitch follow the work-area scale `k·zoom` (display scale ×
  item 35), so the ruler, its labels and the grid look the same at every scale (the same label stride as at 100 %), and a
  shorter span of the record fits the view; buttons 34 / 37 change the time scale as before. Print is unchanged (under
  `with_dpi(96)` the factor is 1).
- 2026-12-11, unit time-scale (review): a new view's default time scale stays the fit at 25 px per sample, as at 100 %
  (zoom-out still reaches the whole record at the current scale), so a fresh view prints the same page at every scale.
  Because print paints at 25 px per sample over the view's width, at a work-area scale `k·zoom` ≠ 1 the printed page
  covers `k·zoom` times the span the screen shows (the rest from past the view's right edge); the stored `View/XScale`
  does not depend on the scale. To be shown to the maintainer.
- 2026-12-11, the maintainer, **replacing "print never changes"** (Goal 3, §3.4 and the lines above about print): the
  printed channel pages follow what the user chose on screen — the channel-area scale (item 35), the time scale, the
  per-lane heights and the panel width the user dragged — but not the Windows display scale, so a record prints the same
  on any PC. The print settings get a checkbox «Print at 100 %» (off by default; remembered with the other print
  settings): when on, the page is printed as before this decision (item 35 = 100 %, the automatic panel width, the
  lanes' heights without their per-lane factors — the view's vertical and time scales stay — and 25 px per sample). The diagram pages are not affected (item 35 does not
  scale them).
- 2026-12-21, milestone 0.10.0 (#370), **replacing the non-goal about diagram printing**: the diagram pages do not depend
  on the display scale either. Their scale is ⌊printer dpi / 96⌋ and they are painted at display scale 100 % (the
  plane's cell is 96 · s / 5 printer pixels at every display scale); at scale 1 the circle and differential pages'
  splitter strip is as wide as the live pane at 100 %. A page printed at 100 % is unchanged.
- 2026-12-21, milestone 0.10.0 (#383), **closing the unit-D deviation above**: where egui's points are not device pixels
  (off Windows at 125 % / 150 %, a Retina 2×) the line widths of the channel area and of the diagrams are rounded to whole
  device pixels by egui's `pixels_per_point` (`dpi::zline` / `dpi::line`: one device pixel at 125 %, two at 150 %, as on
  Windows), and the curves' aliased runs, the sample marks, the plane's characteristic fills and frames and the
  vector diagram's dotted lines and circles are worked in device pixels and the discrete bars snapped to them, so every
  edge lies on a device pixel's edge. On
  Windows (one pixel a point) and on paper nothing changes.
- 2026-12-31, the maintainer (#625), **replacing the marks' size of §2**: a sample's mark is a solid round dot in the
  curve's colour, smaller than the ring it was: about three quarters of `zs(4)`, an even number of pixels wider than the
  pen, so that it is centred on it exactly: 3 at 100 and 125 %, 6 at 165, 175 and 200 %. At 150 % that would be 4 on a
  pen of 2, hardly seen: there it is 5, half a pixel off the pen's middle. The marks show from the same scale as before.
- 2027-01-01, the maintainer (#663, after before / after pictures): the chrome's 1 px outlines are one whole pixel on
  Windows too. A box's outline is its own outermost whole device pixels, at every scale, drawn by one helper
  (`outline.rs`); never `rect_stroke` on a rectangle shrunk by half a point, which egui (it strokes outside the edges)
  spreads over two pixels. A test forbids that form, and window tests keep every 1 px line of the window on whole
  pixels.
- 2027-01-02 (#680): off Windows at a fractional scale the pass of `crisp.rs` also puts a filled bar one point wide (the
  underline of a mnemonic, the dots of a focus frame) on whole pixels, and moves a line drawn with a pen of whole device
  pixels off its clip rectangle's edge, where it was cut in half (one that lay outside stays there). No other fill moves; Windows and whole scales are as before.
