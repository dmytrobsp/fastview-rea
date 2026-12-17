# Accepted differences from the original

Differences from the original that we know about and don't fix, because fixing them is hard or impossible for little
or no benefit and they are almost invisible to a user. Only the maintainer accepts a difference; each entry records
that decision. Deliberate improvements over the original are a different list: [IMPROVEMENTS.md](IMPROVEMENTS.md).

How an entry gets here: the difference is filed as an issue; the maintainer accepts it; the entry is added here, and
the issue is closed as not planned with the `accepted` label and a link to its entry. Reopening the issue reopens the
decision. A difference that is not here and not in IMPROVEMENTS.md is a bug.

Each entry: **what differs**, **where it shows** (how visible), **why it isn't fixed**, **decided** (date, the
maintainer), **issue**.

## The original's artwork

- **What differs**: the original's own bitmaps — its logo, splash screen, About picture, the comment bubble (L9.6) and
  MFC's docking markers (L9.101) — are replaced by our own drawings; the logo and the maker's marks are not reproduced
  at all (#344). The ribbon's and the menus' images are our own icon set (a deliberate change: IMPROVEMENTS.md, the
  CASTOR layout).
- **Where it shows**: the images themselves; behaviour is the original's.
- **Why it isn't fixed**: they are the original's and Microsoft's copyrighted assets, and this project never ships any
  part of the original program.
- **Decided**: 2026-10-30, the maintainer.
- **Issue**: [#50](https://github.com/dmytrobsp/fastview-rea/issues/50).

## Text rendering

- **What differs**: egui rasterises glyphs itself, not GDI with ClearType, so text looks a little heavier than the
  original's (L9.280). The fonts are not the original's either (Inter and Roboto Mono instead of Tahoma and Segoe UI:
  a deliberate change, IMPROVEMENTS.md).
- **Where it shows**: side by side, in stroke weight; layout, wording and behaviour are our own design since 0.8.0.
- **Why it isn't fixed**: GDI's rasterisation isn't available outside Windows, and the fonts are the maintainer's
  choice (2026-12-09).
- **Decided**: 2026-10-30, the maintainer (rasterisation).
- **Issue**: [#52](https://github.com/dmytrobsp/fastview-rea/issues/52).

## Splitter, tab-drag and colour-pick pointers

- **What differs**: over the split bars and while dragging an MDI tab the original shows MFC's own cursors; ours shows
  the system's resize / move cursors in the same places (L9.263, L9.392). While «Выбор...» of the colour dialog picks a
  colour from the screen, the original shows MFC's eyedropper cursor; ours shows the system cross (L9.448).
- **Where it shows**: the pointer's picture only; where it changes and what dragging or picking does are the same.
- **Why it isn't fixed**: egui sets system cursors only and resets the cursor every frame; MFC's cursor images are
  Microsoft's.
- **Decided**: 2026-10-30, the maintainer (splitters, tab drag); 2026-11-27, the controller with the user (the
  colour pick).
- **Issues**: [#53](https://github.com/dmytrobsp/fastview-rea/issues/53), [#36](https://github.com/dmytrobsp/fastview-rea/issues/36).

## Scroll-bar timing and animation, the first window's position

- **What differs**: the original's scroll-bar arrows repeat at the system's settings and its scroll bars animate on
  hover as Windows 11 draws them; ours repeats after 0.4 s, then every 62.5 ms (the system's defaults: 50 ms on its
  15.6 ms timer, as measured on clones) and draws without the animation (L9.40, L9.226). A first window's position is
  Windows' cascade position, which depends on system state (L9.349).
- **Where it shows**: only with non-default system settings, in a hover animation, or in a first window's exact
  position.
- **Why it isn't fixed**: system state and Windows' own drawing; the defaults already match.
- **Decided**: 2026-10-30, the maintainer.
- **Issue**: [#55](https://github.com/dmytrobsp/fastview-rea/issues/55).

## `.sto` records can't be opened

- **What differs**: the original opens `.sto` records of the vendor's configurator by running the vendor's native converter on
  them and reading its output (L3, L9.207); ours stops at the converter step, so a `.sto` record doesn't open.
- **Where it shows**: only for users with `.sto` records, a vendor-specific proprietary format.
- **Why it isn't fixed**: the converter is a separate proprietary program of the original's vendor, and no sample
  record exists to reverse or verify the format against; the vendor's own software reads these records.
- **Decided**: 2026-10-30, the maintainer.
- **Issue**: [#49](https://github.com/dmytrobsp/fastview-rea/issues/49).

## sin / cos of very large angles in formulas

- **What differs**: for |x| ≥ 90 112 rad ours computes a formula's `sin:` / `cos:` with the platform's sin / cos
  (non-finite arguments give NaN in both); the original's runtime (msvcr120) uses a large-argument reduction of its own, less accurate
  than either, so the results differ. Below 90 112 ours matches the original bit for bit (L9.412).
- **Where it shows**: only in a formula channel taking `sin:` / `cos:` of an angle beyond about 5.16 million degrees;
  the signal maths (DFT, phasors) never reach such angles.
- **Why it isn't fixed**: reproducing msvcr120's large-argument reduction would mean reading Microsoft's runtime,
  whose terms forbid reverse engineering; the port it matches below that bound is Intel's BSD-licensed code.
- **Decided**: 2026-10-30, the maintainer (with #72: "values beyond 90 112 and non-finite ones fall back to std").
- **Issue**: [#116](https://github.com/dmytrobsp/fastview-rea/issues/116).

## tan of very large angles in formulas

- **What differs**: for |x| ≥ 12 800 rad ours computes a formula's `tg:` / `ctg:` with the platform's tan; the original's
  runtime (msvcr120) takes its own large-argument path there, so the results can differ in the last digits. Below
  12 800 rad ours is a port of Intel's SSE2 tan that matches the original bit for bit (about 3.4 million angles checked
  on a clone, L9.416).
- **Where it shows**: only in a formula channel taking `tg:` / `ctg:` of an angle beyond about 733 000 degrees, and only
  around the 16th significant digit — no display, cursor readout or printout shows that many.
- **Why it isn't fixed**: porting the large-argument path as well would be about a day's work and more of Intel's code
  under its licence for a difference nobody can see; the same bound was accepted for sin / cos (#116).
- **Decided**: 2026-10-31, the maintainer ("accept it").
- **Issue**: [#131](https://github.com/dmytrobsp/fastview-rea/issues/131).

## A channel drag out of the window

- **What differs**: the original's channel drag is an OLE drag carrying channel numbers only: dropped on another
  running copy of the original, that instance applies *its own* channels with the same numbers (clone: its own channel 0 on its
  vector diagram, its own channels combined on its view); dropped in another program it offers an embedded object whose
  picture can't be drawn (`0x42bd50`, OnDraw `0x45a7c0` returns FALSE). Ours ends a channel drag at the window's edge.
- **Where it shows**: only when a channel is dragged out of the window.
- **Why it isn't fixed**: the original's results there are wrong (another instance's channels, a broken object);
  Copy / Paste moves channels between records in both programs.
- **Decided**: 2026-10-31, the maintainer.
- **Issue**: [#75](https://github.com/dmytrobsp/fastview-rea/issues/75).

## Small pixel offsets in the diagram panes

- **What differs**: a few parts of the diagram panes sit 1–2 px off the original's: «Частотная» is 1 px taller; the
  plane's centre is 2 px lower (L9.236); the circle grid starts 1 px lower (L9.280); after the same splitter drag ours
  ends 1 px lower (MFC moves by the drag distance, egui to the pointer; L9.284). (The main window's other entries of
  this list — the merge bar, the frame lines, the first-run frame — are no longer compared: the original does not
  bind since 0.7.3 and the window was redrawn in 0.8.0; the merge bar still exists, restyled.)
- **Where it shows**: only when the two programs are compared pixel by pixel; layout and behaviour are the same.
- **Why it isn't fixed**: each is a pixel with no visible effect, and several come from fonts and egui's pointer model;
  the project rule accepts small visual differences.
- **Decided**: 2026-11-27, the controller (triage of old issues).
- **Issue**: [#18](https://github.com/dmytrobsp/fastview-rea/issues/18).

## A `.cfg` line missing a field

- **What differs**: the original reads a `.cfg` through a token stream (`0x477050` / `0x4771f0`), so a field missing
  from a line, or empty after a trailing comma, takes the next line's first token. Ours reads line by line: a missing
  field keeps its default, an empty one reads 0 (atof of an empty token, #170).
- **Where it shows**: only with malformed `.cfg` files; well-formed records read the same.
- **Why it isn't fixed**: the original's result there is a misread record; ours keeps the line structure.
- **Decided**: 2026-11-27, the controller (triage of old issues).
- **Issue**: [#204](https://github.com/dmytrobsp/fastview-rea/issues/204).

## «Объединить» after a key press

- **What differs**: with «Объединить» focused, Space or Enter do nothing at once in the original, but the merge then
  happens when the pointer next moves off the button (clone, milestone 0.7.1); no cause was found in the binary. Ours
  merges on a click only (#182).
- **Where it shows**: only after a key press on the focused button, then a pointer move.
- **Why it isn't fixed**: the cause isn't known, and the delayed merge looks like an accident of the original rather
  than a behaviour a user relies on.
- **Decided**: 2026-11-27, the controller (triage of old issues).
- **Issue**: [#206](https://github.com/dmytrobsp/fastview-rea/issues/206).

## MSVCR120's number parsing in the last bit

- **What differs**: the original reads a COMTRADE ASCII record's analog values with MSVCR120's `atof`, which goes
  through an 80-bit intermediate: a value of 13 or more significant digits with an exponent above about 1e16 can differ
  from ours in the last bit (ours is correctly rounded), and an underflowing denormal such as 3e-324 reads 0 in the
  original, the nearest denormal in ours (clone probe of about 6000 inputs, L9.424).
- **Where it shows**: nowhere visible: shown values have 6–7 digits, and every value up to 9 digits reads the same.
- **Why it isn't fixed**: modelling an x87-style 80-bit parse for a last-bit difference nobody can see.
- **Decided**: 2026-11-27, the controller (triage of old issues).
- **Issue**: [#198](https://github.com/dmytrobsp/fastview-rea/issues/198).

## Lower-casing 199 rare characters

- **What differs**: the original lower-cases wide text with MSVCR120's `towlower`, which leaves 199 BMP characters
  unchanged that ours lower-cases — parts of Latin extended, Greek (U+037F, U+03F4), Cherokee, Georgian, newer
  Cyrillic-supplement, Coptic, Glagolitic, capital sharp s (U+1E9E) and the Ohm, Kelvin and Angstrom signs (U+2126,
  U+212A, U+212B) (clone probe, L9.424). The single-byte 1251 fold is the same for all 256 bytes.
- **Where it shows**: only for a UTF-8 channel or file name containing one of those characters, in a case-insensitive
  comparison (a formula's name lookup, the window list's sort).
- **Why it isn't fixed**: ours follows Unicode; copying the runtime's gaps would buy nothing for such names.
- **Decided**: 2026-11-27, the controller (triage of old issues).
- **Issue**: [#199](https://github.com/dmytrobsp/fastview-rea/issues/199).

## Windows 10 before 1607 above 100 %

- **What differs**: on Windows 10 1507 / 1511 at more than 100 % display scaling ours starts (the DPI functions are
  resolved at run time) but keeps one point per device pixel and the chrome's 96 dpi: content crisp at 1:1, the ribbon,
  captions, menus and dialogs at their 100 % size — not v0.3.0's egui-scaled fallback (from the code, not run).
- **Where it shows**: only on those two Windows 10 releases (2015), out of Microsoft's support since 2017, at more
  than 100 %.
- **Why it isn't fixed**: no such system is available to test a fix on, and the releases are long unsupported.
- **Decided**: 2026-11-27, the controller (triage of old issues).
- **Issue**: [#85](https://github.com/dmytrobsp/fastview-rea/issues/85).

## `.osc` records can't be opened or saved

- **What differs**: the original opens and saves OSC2 `.osc` oscillograms (recorders of some protection devices: the
  reader `0x4524b0`, Save As with the OSC2 filter writing the record's own bytes `0x44ca80`, the finder listing them);
  ours reads and writes none — an `.osc` given by the open dialog, a drop, the command line or the recent-files list
  fails with the box a failed record gives (string 124 with the path as given).
- **Where it shows**: only for users with `.osc` records, a proprietary format of rare protection devices.
- **Why it isn't fixed**: the project doesn't use these devices and no sample record is available to verify the format
  against.
- **Decided**: 2026-11-27, the controller (triage of open issues).
- **Issue**: [#59](https://github.com/dmytrobsp/fastview-rea/issues/59).

## The colour pick's ring on an unmatched colour

- **What differs**: while «Выбор...» of the colour dialog previews a colour that matches no cell of the hexagon, the
  original keeps the ring on the previously selected cell; ours shows the ring on no cell until the colour matches one
  (L9.448; clone, 0.7.2's small-features re-review).
- **Where it shows**: only during a pick, over a colour the hexagon doesn't hold.
- **Why it isn't fixed**: a transient look during the pick; the picked colour and the swatch are the same.
- **Decided**: 2026-11-30, the controller with the user.
- **Issue**: [#276](https://github.com/dmytrobsp/fastview-rea/issues/276).

## The plane's centre line in a tiny printed margin rectangle

- **What differs**: when page margins leave the circle / differential page's margin rectangle under about 150 device
  px, ours prints the plane's centre line one point left of the original's (ours lays the plane out in whole points, the
  original in device pixels; clone, Print to PDF at 600 dpi, 0.7.2's print-3).
- **Where it shows**: only with margins that leave a few centimetres of the sheet, and only by one point.
- **Why it isn't fixed**: invisible at any usable margin; matching would mean a device-pixel layout for one case.
- **Decided**: 2026-11-30, the controller with the user.
- **Issue**: [#278](https://github.com/dmytrobsp/fastview-rea/issues/278).

## The scroll-bar context menu's frame

- **What differs**: the scroll-bar menu (Scroll Here, the ends, the pages, the lines) has the system's items, order and
  rules in both programs, but ours draws it in its own popup look (the gutter, MFC's colours) where the original shows
  Windows 11's own menu (L9.445).
- **Where it shows**: the menu's frame and colours on a right-click over a scroll bar.
- **Why it isn't fixed**: ours draws every menu itself; the commands and their effect are the same.
- **Decided**: 2026-11-30, the controller with the user.
- **Issue**: [#281](https://github.com/dmytrobsp/fastview-rea/issues/281).

## One turned ellipse at a plane's scale step

- **What differs**: a turned ellipse's plane extent follows GDI's Bézier flattening, modelled from clone probes: 150 of
  151 probes equal the original; one (a 67 × 30 ellipse at 126°, its left tip within a sixteenth of the lattice) gives
  the plane scale's next step in ours. GDI's flattening threshold lies somewhere between 0.63 and 0.67 px and can't be
  pinned down from the probes (L9.445, #272).
- **Where it shows**: only for an ellipse whose extreme lands exactly on a scale step at such an angle.
- **Why it isn't fixed**: matching it would need GDI's internal threshold, which isn't observable more precisely.
- **Decided**: 2026-11-30, the controller with the user.
- **Issue**: [#272](https://github.com/dmytrobsp/fastview-rea/issues/272).

## The quick-analysis sheet's first focus

- **What differs**: the quick-analysis sheet opens with no control focused in ours, while the original focuses the
  page's first control (on page 543, «Ia») (clone, milestone 0.7.2).
- **Where it shows**: the first Tab or arrow key after the sheet opens (from nothing in ours, from the first control
  in the original).
- **Why it isn't fixed**: the user's decision: not wanted.
- **Decided**: 2026-12-01, the user.

## Scroll bars: unmeasured thumbs and corner, the catch-up after a stall

- **What differs**: the thumbs of the scroll bars inside dialogs (the tree and list) and the grids follow the
  oscillogram's measured look (whole pixels, paler end rows) by analogy, not measured against the original; the 1 px
  notch in the planes' scroll-bar corner was measured in the original at 100 % only, while ours draws it at every scale;
  when ours' own UI thread stalls for more than 0.25 s while an arrow or the track is held, ours takes up to four steps
  at once where the original's coalesced timer takes one (L9.461).
- **Where it shows**: a pixel in a thumb or a corner; a held bar after a freeze of ours.
- **Why it isn't fixed**: small and rare; measuring them would take clone runs for little gain.
- **Decided**: 2026-12-01, the user.

## A diagram outside on a monitor with another display scale

- **What differs**: a diagram window outside the main window (#156) that lies on a monitor whose display scale differs
  from the main window's is drawn at the main window's scale (one egui zoom serves every window) and stretched by the
  system, so it is correct in size but slightly soft. Outside windows are also made on Windows only in 0.9.0: on Linux and macOS a diagram floats inside the
  program's window as before.
- **Where it shows**: a diagram dragged to a second monitor of another scale (text and lines a little blurred); a diagram
  that cannot leave the main window on Linux and macOS.
- **Why it isn't fixed**: drawing each window at its own monitor's scale needs a rendering pass per scale and per-window
  scale handling that the window library does not give; the maintainer chose the soft but correct result over that work.
  Outside windows on Linux and macOS were left out of this milestone's scope (design decision 20).
- **Decided**: 2026-12-14, the maintainer (decision 22 of [the design](design/2026-12-14-floating-diagrams.md); the
  Windows-only limit is decision 20, the maintainer's).
- **Issue**: [#156](https://github.com/dmytrobsp/fastview-rea/issues/156).
