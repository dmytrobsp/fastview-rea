# Releases of dmytrobsp/fastview-rea

12 releases, newest first: tag, title, date, assets and notes.

## v0.9.0: CASTOR 0.9.0

- Published: 2026-12-18T10:00:48Z
- Draft / prerelease: False / False
- Assets: `castor-linux-x86_64.tar.gz` (11107063 bytes), `castor-windows-x86_64.zip` (7241355 bytes)
- URL: https://github.com/dmytrobsp/fastview-rea/releases/tag/v0.9.0

### Notes

CASTOR 0.9.0 lets you move diagram windows outside the program and show a diagram type several times. It also fixes the problems reported after 0.8.0.

## Several diagrams of one type: #156, #426
- **Diagram buttons.** The first click on a diagram button shows the diagram. Each further click adds a new, clean one: default options and no channels chosen.
- **Numbering.** Diagrams of a type are numbered 1, 2, 3… without gaps. When one is closed, the later ones move down a number.
- **All diagrams are equal.** Each has its own options, view, characteristic and visor choice. The channels saved with the record belong to diagram 1.
- **Channel menu.** When a type has several diagrams, the channel menu lists each one, so you choose where a channel is shown.
- **Printing.** Each shown diagram prints on its own page.

## Diagram windows outside the program (Windows): #156, #423
- **Taking a diagram out and back.** Drag a diagram out by its caption, or double-click the caption. To dock it back, drop it on a dock marker, or double-click the window's title bar.
- **A full window.** An outside window has its own taskbar button. You can minimise, maximise and snap it on its own, and its title bar is white in any Windows theme.
- **Main window on top.** A click in the main window brings it, with its menus and dialogs, above the outside windows.
- **Keys and channels.** The program's keys work in an outside window, including the visor keys. You can drop channels on an outside diagram.
- **On Linux and macOS**, diagrams float inside the program as before.

## Circle and differential diagrams: #424
- **Clipping.** Nothing is drawn outside the grid, on screen or on paper.
- **Zoom.** Drag with the right button to zoom to a rectangle. A short right click still opens the menu. In a zoomed view, the mouse wheel and + / − zoom about the centre.
- **Pan.** Drag with the middle button to pan. A zoomed view can be panned over everything the unzoomed view showed, and the scroll bars follow.
- **Labels.** The axis labels never overlap and stay inside the grid, also in a narrow window.

## Fixes
- **Horizontal visors.** ГВ1 / ГВ2 work on computed channels (#405).
- **Visor keys.** A visor moved with the arrow keys past the edge scrolls the view and is drawn where the status bar says (#425).
- **Tab strip.** The record tab strip is flat, and the yellow frame is gone (#406, #407).
- **Channel names.** A channel name uses the room up to its value. A discrete bar takes the curve colour (#408, #409).
- **Renaming.** A renamed channel stays on every diagram, also after undo.

## Notes
- **Windows.** The Windows build needs Windows 10 or later.
- **Downloads.** `castor-windows-x86_64.zip`, `castor-linux-x86_64.tar.gz`. This release has no macOS archive: GitHub's macOS build machines were unavailable (#444).

## v0.8.0: CASTOR 0.8.0

- Published: 2026-12-14T09:12:25Z
- Draft / prerelease: False / False
- Assets: `castor-linux-x86_64.tar.gz` (10933024 bytes), `castor-macos-universal.tar.gz` (14497098 bytes), `castor-windows-x86_64.zip` (7049683 bytes)
- URL: https://github.com/dmytrobsp/fastview-rea/releases/tag/v0.8.0

### Notes

FastView-REA is now **CASTOR** (COMTRADE Analysis & Synthesis Tool for Oscillogram Records). This release brings a new window layout and one flat light look. The interface is in Ukrainian and English, the graph follows the display scaling, and lanes can be resized and reordered with the mouse. Every deliberate change is listed in [docs/IMPROVEMENTS.md](https://github.com/dmytrobsp/fastview-rea/blob/v0.8.0/docs/IMPROVEMENTS.md).

## The name: #344
- The program and its files are named **CASTOR** (`castor`, `castor.exe`). The original's maker, logo, site and name are gone from the window, «About», the splash screen, the status bar and the printed page.
- Settings saved by FastView-REA are read once and carried over.

## The new layout: #92
- **Title bar.** Its own title bar at the standard Windows height.
- **Ribbon.** A one-row ribbon with new icons. Functions that are not built yet show as disabled buttons.
- **Narrow windows.** «Діаграми» / "Diagrams" collapses into one drop-down. If the ribbon still does not fit, scroll it with the arrows at its ends or with the mouse wheel. The big buttons never shrink.
- **Look.** Record tabs and one flat light look, with Inter for the interface and Roboto Mono for values.
- **Channel header.** Channel names are in bold. Each lane's unit column is just wide enough for its unit, so the values sit close to the panel's edge.
- **-DC, -1 and RMS** appear in a channel's header only while that function is on; a click on one switches it off.
- **-A, -D, -C** hide and show the analog, discrete and computed channels. The name colour and the curve colour are set separately.
- **Lanes with the mouse.**
  - Drag a lane's bottom border to change its height; with several lanes selected, all of them change.
  - Drag the channel panel's right edge to change its width.
  - Drop a lane between two others to move it there: a blue line shows where. Dropping it on a lane's middle still merges the two.
- **Status bar.** One field per shown visor.

## Languages: #348, #88
- The interface is in **Ukrainian and English**. It follows the system language and can be changed in the settings, where the change applies at once.
- You can add your own language, or change single texts, from a template.
- Texts never run out of their space: a long one is made smaller or cut with «…» and a tooltip.
- The demo record and the characteristic library come in both languages. Saved files do not depend on the interface language.

## Display scaling: #155, #354
- **Display scaling.** The channel area, the time axis and the diagrams follow the Windows display scaling, so at 150–200 % the text and lines are no longer tiny.
- **Channel-area scale.** A new drop-down in the ribbon scales the channel area alone from 75 % to 200 %.
- **Printing** follows what you set on screen: the channel-area scale, the time scale, the lane heights and the panel width. It does not depend on the Windows scaling, so a record prints the same on any PC. «Print at 100 %» in the print settings prints the page as before.

## Fixes
- **Renaming channels.** A double click on a channel name opens the rename field with the whole name selected. Before, the field closed at once (#393).
- **Two tab groups side by side.** Context menus, renaming and every drag act only on the record you work in (#399).
- **Printing.** «Сохранить в PDF…» / "Save to PDF…" gets focus and keyboard fixes and a busy cue. On Linux and macOS the temporary PDF no longer has a guessable name (#341, #342, #343).

## Notes
- **Windows.** The Windows build needs Windows 10 or later.
- **Downloads.** `castor-windows-x86_64.zip`, `castor-linux-x86_64.tar.gz`, `castor-macos-universal.tar.gz`.

## v0.7.3: FastView-REA 0.7.3

- Published: 2026-12-03T13:15:43Z
- Draft / prerelease: False / False
- Assets: `fastview-linux-x86_64.tar.gz` (9985103 bytes), `fastview-macos-universal.tar.gz` (12647534 bytes), `fastview-windows-x86_64.zip` (6136369 bytes)
- URL: https://github.com/dmytrobsp/fastview-rea/releases/tag/v0.7.3

### Notes

FastView-REA 0.7.3 makes printing vector and moves Windows printing to the system's own print window. It also brings the fixes and changes asked for after 0.7.2: the ОМП feature is removed, the About entry and the parameters bar move or go, floating diagrams resize properly, merged records no longer slow the window, and records with mis-encoded channel names are easier to fix. From this release on, FastView-REA no longer follows the original program's behaviour where a better one is obvious; every deliberate change is listed in [docs/IMPROVEMENTS.md](https://github.com/dmytrobsp/fastview-rea/blob/v0.7.3/docs/IMPROVEMENTS.md).

## Printing: #263, #334, #335, #336
- **Vector pages.** Printed pages are drawn as lines, shapes and real text instead of one picture per page. A PDF made by printing has selectable, searchable text with the program's fonts embedded, and is far smaller: a 10-page job that was 12.9 MB in 0.7.2 is 151 KB now.
- **The Windows print window.** «Печать» opens the Windows 10 / 11 print window with a live preview of the pages. The five «Диаграмма» choices are switches in it, and the preview follows them. The printer, copies, page range, paper, orientation, duplex and colour come from Windows.
- **A small status window** shows «Стр. n из m» while the pages are made, with «Отмена». Closing the program mid-print cancels the job.
- **«Параметры страницы»** is the system page setup on Windows, showing the actual page in its sample. It sets margins and orientation; the printer and paper are chosen in the print window.
- **«Сохранить в PDF…»** is one command on every platform. It asks for a page range and a paper size first, then writes a vector PDF. On Linux and macOS the same vector PDF goes to the printer.
- **Smooth previews.** The print window's preview, «Предварительный просмотр» and the page-setup sample are anti-aliased, so a curve no longer looks ragged when the page is shrunk.
- **Microsoft Print to PDF** keeps dense waveforms as vector lines. It used to turn them into images (a 28-page job: 34 MB, now 658 KB).

## The window and the views: #318, #319, #320
- **«О программе...»** moved to «Файл» → «Дополнительно» (F10, F, X, B). The «?» button is gone.
- **The «Параметры осциллограммы» button and the parameters bar** are removed. The oscillogram takes the space.
- **Floating diagrams.** A drag inside a floating diagram no longer moves or shakes it. Resizing from any edge or corner moves only that edge; the opposite edge stays put, at every display scale.

## Records: #321, #322, #323, #325
- **Mis-encoded channel names.** «Имя канала задано неправильно.» appears once per record instead of after every operation. The program then offers to change the names' encoding, showing how the names read in each code page.
- **A `.set` file keeps a UTF-8 or KOI8-R code page**, and a code page change marks the record modified.
- **Merging records of different sample rates** no longer slows the window (a frame took 80–90 ms after a merge; now about 0.1 ms).
- **Idle frames** no longer copy the document's settings.

## Removed: #324
- **ОМП** (fault location): the ribbon tab, its windows and its engine are gone. Settings files with an ОМП section still open without messages, and the section is kept when the file is saved.

## Notes
- The Windows release grows by about 2.8 MB, for the PDF writer and the system print window.
- Printing on Windows needs Windows 10 (version 1809) or later.

## v0.7.2: FastView-REA 0.7.2

- Published: 2026-12-01T10:43:14Z
- Draft / prerelease: False / False
- Assets: `fastview-linux-x86_64.tar.gz` (8997036 bytes), `fastview-macos-universal.tar.gz` (10784095 bytes), `fastview-windows-x86_64.zip` (5213523 bytes)
- URL: https://github.com/dmytrobsp/fastview-rea/releases/tag/v0.7.2

### Notes

FastView-REA 0.7.2 fixes every open bug and fidelity gap before the next milestone's larger rework. It adds two small features (an eyedropper in the colour dialog and the program's own icon) and removes the `.osc` format and the help entries. Every change was checked against Fast View 5's binary and reviewed by an independent reviewer before it merged. At the end of the milestone, the fixed issues were run side by side with the original in throwaway Windows VMs. Where FastView-REA does better than the original on purpose, it says so in [docs/IMPROVEMENTS.md](https://github.com/dmytrobsp/fastview-rea/blob/v0.7.2/docs/IMPROVEMENTS.md). Small differences that were accepted are listed in [docs/ACCEPTED-DIFFERENCES.md](https://github.com/dmytrobsp/fastview-rea/blob/v0.7.2/docs/ACCEPTED-DIFFERENCES.md).

## Loading and files: #32, #59, #212, #215, #256, #289
- **Opening a record** builds its derived data once, after its `.set`. The progress bar ends when the load does, and the `.set`'s formulas no longer run on the window's thread.
- **A `.set`** keeps its ratios and the names given to pasted lanes (AliasName), and a formula channel's AliasName is shown as its name, as in the original.
- **The `.osc` format is removed** (open and save).
- Merge padding ties and a digital channel's hand-edited ratios are read as the original reads them.

## The oscillogram: #231, #232, #243–#245, #247, #250, #251, #258–#261, #291, #303, #305
- **«Синхронизация» no longer crashes** when «Канал 1» was chosen on another record (#303).
- **The merge bar** stays through a paste's undo, when its record closes, and with no record open, as in the original.
- **Zoom and Shift+wheel** start at the original's first sample, and the vertical bar keeps its position across dialogs as the original does.
- **Lanes with infinite or NaN values** are drawn, labelled and printed as in the original, and a pasted lane is clipped to the plot.
- **A визир switched on past the end of a short record** stops at the last sample (an improvement).

## Scroll bars: #227, #279, #280, #282, #312, #314
- **The diagrams' and the oscillogram's scroll bars** look and behave like the system's: the thumbs lie on whole pixels with the original's end rows, the corner square, the hot arrows and the context menu.
- **A held arrow or track** repeats at the system's rhythm: after 0.4 s, then every 62.5 ms, evenly, even when frames are slow. A held track stops under the pointer, and a press held still on a thumb moves nothing.

## Diagrams: #226, #242, #272, #283
- **The planes' extents** follow GDI's scan conversion and curve flattening, so a polygon's top vertex, a turned ellipse and a circle give the original's scale steps.

## Printing: #229, #230, #238, #240, #257, #262, #277, #292, #302, #304, #306, #307
- **A printing status window**, as the original's, shows the document, the page being sent, the printer and its port, with a themed «Отмена». Pages are made one by one inside the print job, and cancel works between them.
- **The driver's save dialog** (Print to PDF) opens at the original's place: the original's framework centres it over the status window, and ours now follows the same rule.
- **The printed oscillogram** starts at the view's first sample, takes the view's width without its scroll bar, and keeps thin lines dark on a very wide view in a narrow margin rectangle.
- **Zero-height frequency bars**, the diagram pages' thresholds, and the margin refusal box's place match the original.

## Display scaling and the window: #219, #224, #225, #241, #246, #285
- **At 100–200 %** the ribbon's rows, the caption buttons' widths, the docked column, the collapse order of the ribbon's groups, the status bar's bitmaps and the window's edges match the original, in both a normal and a maximised window.

## Keyboard and dialogs: #16, #214, #216, #239, #273, #284, #290, #308
- **Arrow keys in dialogs** follow the dialog manager's rules. A label or a group box takes no focus, and a disabled one is passed over, so the arrows stop where the original's do. The quick-analysis pages, the settings and the finder are covered, and the labels grey with their controls.
- **A menu cut by the work area** can be walked by keys, and a menu that fits above its button opens as in the original.
- **«Коэффициенты трансформации»** selects and edits cells the spreadsheet way: drag, Shift and Ctrl selection, F2 or typing to edit (an improvement).

## New and removed: #36, #40, #56
- **The colour dialog's «Выбор...»** picks a colour from anywhere on the screen.
- **fastview.exe** has its own icon, and its common controls use the system's visual style, as the original's do.
- **The help entries are removed**: there is no help file, so the «?» menu keeps «О программе...» and «Параметры страницы» has no «Справка».

## For developers: #43, #233, #236, #252, #274, #314
- The Hyper-V test harness can run a clone on the host's GPU, measures held scroll bars on ours, and handles dead programs and failed bases. The improvements register lists every deliberate difference.

## v0.7.1: FastView-REA 0.7.1

- Published: 2026-11-26T13:18:55Z
- Draft / prerelease: False / False
- Assets: `fastview-linux-x86_64.tar.gz` (8935437 bytes), `fastview-macos-universal.tar.gz` (10659410 bytes), `fastview-windows-x86_64.zip` (5157372 bytes)
- URL: https://github.com/dmytrobsp/fastview-rea/releases/tag/v0.7.1

### Notes

This release finishes 0.7.0's follow-ups and verification debt and adds no new features. It covers channel drags and panes, the `.cfg`'s numbers, display scaling up to 200 %, system dialogs and menus, printing, and the keyboard. Every change was checked against Fast View 5's binary and reviewed by an independent reviewer before it merged. At the end of the milestone every fixed issue was also run side by side with the original in throwaway Windows VMs. Where FastView-REA now does better than the original on purpose, it says so in [docs/IMPROVEMENTS.md](https://github.com/dmytrobsp/fastview-rea/blob/v0.7.1/docs/IMPROVEMENTS.md).

## Records and files — #170, #171, #192, #174, #193
- **The `.cfg`'s numbers** are read as the original reads them. A present but unreadable field counts as 0, and a ratio field of 0 shows an infinite value, as in the original.
- **A BINARY record of three rows or fewer** opens. The original crashes on it, so this is an improvement.
- **Saved files after a lane paste** match the original's `.hdr` and `.set`. The `.cff` stays consistent, an improvement. A record comment keeps its line endings.
- **A failing definition batch** shows its error box from every command that runs it, and the failing definition stays in the list.

## Panes and drags — #157, #161, #162
- **The drag's drop cursors** are the original's, both the move and the copy cursor.
- **A pane floated for the first time** opens at the original's place and size.
- **A double-click on a floating group's tab** docks that pane back.

## Keyboard and scrolling — #182, #183, #186, #196
- **Shift + wheel** steps the horizontal bar exactly as the original does: one notch back returns to the same place.
- **«Объединить»** merges by a click only, as in the original. After a press on the ribbon, the keys stay with the merge bar.
- **Dialog arrow keys** follow every dialog's own control groups.

## Display scaling — #167, #172, #173, #175, #176, #179
- **The status bar's size grip and last pane** are drawn per look at 100–200 %.
- **The property grids** take their font and row height at 125 / 150 %.
- **The oscillogram's scroll bars** have the original's band height and the vertical bar's floor.
- **A first run at 175 / 200 %** gives the original's frame. The status bar's font and panes at those scales match the original's.

## Windows — #178, #190
- **System dialogs no longer keep the program busy.** This covers Open, Save, the folder browser, the finder's delete, and the printer driver's own save dialog when printing to PDF.
- **Popup menus** stay within the screen's work area. A menu taller than the screen scrolls.

## Printing — #158, #187, #191, #194
- **A frequency bar with no height** is drawn as in the original: nothing on screen, a thin line on paper.
- **On a real print** the vector legend starts as in the original, and the vector and frequency pages are no longer cut at the margin.
- **Over the print preview**, Ctrl+C / V / Z / Y work, and the driver's orientation is kept.
- **A characteristic's plane** keeps the original's cell size for circles and ellipses at its edges.

## Tools — #181, #188, #220, #222
- The Rust toolchain is pinned. The CI no longer depends on the platform's maths library.
- Throwaway Windows test VMs can now also run on a Windows host under Hyper-V.

## Known differences
- On paper, a frequency bar with no height prints a line about twice the original's height (#238).
- MSVCR120's rounding of some very long numbers and its case mapping of 199 rare characters are not modelled (#198, #199; the maintainer decides whether to accept them).
- Smaller open items are listed in the [later milestone](https://github.com/dmytrobsp/fastview-rea/milestone/2).

## Downloads
One archive per platform: Linux x86-64, Windows x86-64 and macOS (universal). Each has the program, its documents and its licences at the archive's root.

**Full list of issues:** [milestone 0.7.1](https://github.com/dmytrobsp/fastview-rea/milestone/6).

## v0.7.0: FastView-REA 0.7.0

- Published: 2026-11-01T04:22:17Z
- Draft / prerelease: False / False
- Assets: `fastview-linux-x86_64.tar.gz` (8898315 bytes), `fastview-macos-universal.tar.gz` (10616324 bytes), `fastview-windows-x86_64.zip` (5096729 bytes)
- URL: https://github.com/dmytrobsp/fastview-rea/releases/tag/v0.7.0

### Notes

The follow-ups of 0.6.0, older verification debt and long-standing bugs: channel drags between records, auto-hidden panes, the formula editor's definitions, files compared byte for byte with Fast View 5's, display scaling above 100 %, Windows 11's window frame, the keyboard in the frame's own controls and dialogs, and the print path. Every change was checked against Fast View 5's binary and, where it could be run, side by side in throwaway Windows VMs, and reviewed by an independent reviewer before it merged. Where FastView-REA now does better than the original on purpose, it says so in [docs/IMPROVEMENTS.md](https://github.com/dmytrobsp/fastview-rea/blob/v0.7.0/docs/IMPROVEMENTS.md).

## Channel drags and pasted lanes — #73, #74, #76, #133
- **The drag cursor** follows the original's: the four-way cursor only over a drop target, the no-entry cursor elsewhere.
- **A channel dropped on another record's view does nothing** (an improvement — the original combined the wrong channels there).
- Pasted lanes can be dragged and dropped like file channels, on lanes and on the frequency and vector panes.

## Panes — #124, #126, #127, #128, #143, #149
- **A double-click on a pane's tab** floats that pane, as in the original.
- **Slid-out panes** are as large as when docked; unpinning a pane that shares a slot gives it back its own size; closing the front pane of a slid-out group keeps the group out.

## Formulas and diagrams — #23, #30, #31, #93
- **The formula editor's definitions** are evaluated, checked and saved in the list's order, kept rows included; loading settings, the flag and value-mode commands and «Коэффициенты» treat them as the original does.
- **A formula naming its own or a later definition** fails with the original's message, and a channel read after an analysis function takes the original's late value.
- **The diagrams refresh** after every command that refreshes them in the original.
- **The frequency diagram's «% of the fundamental» labels** read «0» for a constant channel (an improvement — the original prints percentages made of rounding noise).

## Files — #28, #42
- **Saved files are byte for byte the original's:** `.omp`, `.cfg` / `.dat` / `.set` and `.cff`, for ASCII and BINARY records, after an ОМП run, with pasted lanes.
- **A BINARY record's row size** is taken from the data as the original does, so records with 8–15 digital channels read correctly; a `.cff` written with CRLF line ends reads from its first byte.
- **ADC mode** shows the bare code with no unit on every lane, pasted lanes included; a formula channel's frequency bars are corrected like a file channel's.

## Display scaling — #35, #45, #147, #138–#141, #44
- **At 125 % and 150 %** a record opens at the original's first zoom; the diagrams' grid, the status bar's font and panes, «Параметры ОМП»'s grid and the planes' scroll bars follow the original's sizes; diagram and oscillogram printouts use the original's scale.
- **The status bar** carries the size grip in a normal window, and it resizes the window.
- **A context menu** that doesn't fit below the pointer opens upward from it.

## Windows — #33, #34, #136, #146
- **Windows 11's snap layouts** appear over the maximise button, and the window has its shadow back.
- The window no longer repaints about 12 times a second while idle (the splash's timer).
- A lane's «*K» icon follows the original's test of the stored ratio values.

## Keyboard — #24, #25, #26, #145, #148
- **The merge bar's controls and the document list's ▾** take the keys as the original's; Tab doesn't move between them.
- **The parameter grid** pages by PgUp / PgDn and scrolls a key-selected row into view.
- **Dialog arrow keys** follow the dialogs' own control groups, skipping disabled controls.
- Shift+Insert / Ctrl+Insert work in text fields and are ignored elsewhere; the rename and level edits act when Enter or Esc is released.

## Printing — #21, #22, #27
- **«Свойства...»** no longer freezes the window: the printer driver's dialog appears over the program, and its choice is used for the job.
- Over the print preview, Ctrl+P, Ctrl+S and Ctrl+O work as in the original; the preview's sheet and the vector page's header match the original's.

## The record and tools — #41, #134, #137, #153
- The record of the original's behaviour has its stale verdicts corrected and most "not determined" marks settled.
- The synthetic test-record tools cover more formats and check fixtures for copied values.

## Known differences
- MSVCR120's rounding of some very long numbers and its case mapping of 199 rare characters are not modelled (#198, #199 — for the maintainer to accept or not).

## Downloads
One archive per platform, the program, its documents and licences at the archive's root: Linux x86-64, Windows x86-64 and macOS (universal).

**Full list of issues:** [milestone 0.7.0](https://github.com/dmytrobsp/fastview-rea/milestone/5).

## v0.6.0: FastView-REA 0.6.0

- Published: 2026-10-31T20:14:21Z
- Draft / prerelease: False / False
- Assets: `fastview-linux-x86_64.tar.gz` (8844009 bytes), `fastview-macos-universal.tar.gz` (10517607 bytes), `fastview-windows-x86_64.zip` (5046573 bytes)
- URL: https://github.com/dmytrobsp/fastview-rea/releases/tag/v0.6.0

### Notes

The follow-ups of the last two releases: the remaining calculation differences down to the last digit, auto-hidden and floating panes, the keyboard focus that decides what Copy takes, code pages, display scaling above 100 %, and the oscillogram view's first zoom. Every change was checked against Fast View 5's binary and side by side in throwaway Windows VMs, and reviewed by an independent reviewer before it merged. Where FastView-REA now does better than the original on purpose, it says so in [docs/IMPROVEMENTS.md](https://github.com/dmytrobsp/fastview-rea/blob/v0.6.0/docs/IMPROVEMENTS.md).

## Calculations — #105, #106, #107, #108, #115, #121
- **Formulas read channels as the original does:** scaled before the constant part is taken off (with «Удалить постоянную» / «Инвертировать»), and in the ADC-codes mode as raw codes.
- **`tg:` / `ctg:`** use a port of Intel's tan that gives exactly the original's last digit for every angle below about 733 000°.
- **ОМП** forms its sequence components and divides complex numbers exactly as the original, so on very clean records the визиры land on the same sample as the original's.
- Every sin / cos in the calculations is now tested on every platform.

## Merged channels — #100, #101, #102, #103, #104
- **«Объединить»** takes each channel's own sampling rate for the common rate and the padding, and after a rate change in «Параметры файла» merged lanes stop where the original's stop.
- Pasted lanes can be dragged onto other lanes (refused with the original's message 1086); digital lanes are left out of lane drags, as in the original.
- Formula channels and pasted lanes can be dropped on the frequency and vector diagrams.

## Panes and the keyboard focus — #109, #110, #111, #112, #113, #65, #83
- **Auto-hidden panes:** a slid-out side or top pane now starts below the window's caption row, so its pin and «×» show and work on every edge (an improvement — in the original they lie hidden under the caption). The pane stays out while the pointer rests near it, as the original's.
- **Pulling a tab out of a tab strip** floats its pane after the same short drag as a caption, scaled with the display, with the move cursor (new).
- **What Copy takes** follows the original's keyboard focus: a press on a pane's tab, a closed dialog, a change of document, the merge bar's controls. A pane of a tabbed group that is hidden keeps the focus, as in the original.
- **Floating and slid-out panes** do nothing while a dialog is open, and a channel dropped on a floating or slid-out window goes to that window, not to what lies underneath.

## Code pages — #81, #82, #114
- **A name pasted or merged into a record whose code page can't hold its letters** (і ї є ґ in KOI8-R or 866) is kept as typed across «Кодировка» switches (an improvement — the original turns such letters into «?»).
- A code page stored in a record's settings other than the usual ones is read as the original reads it, and written back unchanged.
- ОМП's fault flags keep a channel's own name when the run takes it over.

## Display scaling and the view — #78, #80, #69, #79, #118, #119, #68
- **At 125 % and 150 %** dialogs are laid out in the original's dialog units, fonts are whole pixels, and «Параметры ОМП»'s toolbar and buttons sit as in the original.
- **The oscillogram's first zoom** when a record opens now matches the original's: it follows the size Windows gives a new document window, measured on the original.
- In a narrow window the status bar keeps the same panes as the original's.
- A lane's «*K» icon follows the channel's own display mode.
- Copy with the oscillogram focused was checked: it already puts the same picture formats as the original (#68).

## Tools
- A generator of synthetic test records with the structure of a real recorder file and every value invented, and a check that nothing of the real record is copied (#67) — for testing without users' records.

## Known differences
- A formula's `tg:` / `ctg:` of an angle beyond about 733 000° uses the platform's tan, not the original runtime's (#131), as for `sin:` / `cos:` beyond about 5 million degrees (#116).

## Downloads
One archive per platform, the program, its documents and licences at the archive's root: Linux x86-64, Windows x86-64 and macOS (universal).

**Full list of issues:** [milestone 0.6.0](https://github.com/dmytrobsp/fastview-rea/milestone/4).

## v0.5.0: FastView-REA 0.5.0

- Published: 2026-10-31T05:33:36Z
- Draft / prerelease: False / False
- Assets: `fastview-linux-x86_64.tar.gz` (8829806 bytes), `fastview-macos-universal.tar.gz` (10491565 bytes), `fastview-windows-x86_64.zip` (5032692 bytes)
- URL: https://github.com/dmytrobsp/fastview-rea/releases/tag/v0.5.0

### Notes

Calculations that match the original to the last digit, and docked, floating and auto-hidden panes that behave as the original's. Every change was checked against Fast View 5's binary and side by side in throwaway Windows VMs, and reviewed by an independent reviewer before it merged. Where FastView-REA now does better than the original on purpose, it says so in [docs/IMPROVEMENTS.md](https://github.com/dmytrobsp/fastview-rea/blob/v0.5.0/docs/IMPROVEMENTS.md).

## Calculations — #72, #60, #57, #71
- **The original's sin / cos, bit for bit.** The spectrum, phasors, RMS, harmonics, frequency correction, ОМП and formula functions now use a port of Intel's SSE2 sin / cos (BSD licence, `LICENSE-intel-libm.txt`) that gives exactly the same last bit as the original's runtime, on every platform; the angles are formed in the original's order. Labels that used to differ in the last printed digit — most visibly the harmonics of a channel holding a constant value — now read as the original's.
- **The display factor per sample.** In «Вторичные» on a primary record (and with «Удалить постоянную» / «Инвертировать»), every sample is scaled before the sums, as the original does, so values agree to the last bit.
- **«% of the fundamental»:** the fundamental's own label always reads «100» (the original sometimes prints «100.0» — a rounding accident).
- **After «Объединить», then a change of the record's rate in «Параметры файла»,** the merged channels keep their own sampling period for RMS, A1, phasors, the frequency diagram and formula functions, while channels added later use the new rate — as in the original.
- **«Совместить каналы»** (and dropping lanes onto a lane) refuses channels of different rates with the original's message «Выбранные каналы имеют разную частоту», changing nothing. Formula lanes can now be dragged too.

## Panes — #61, #62, #63, #64, #70, #77, #90
- **Auto-hidden panes:** the strips sit where the original's do on all four edges (beside the ribbon, not below it), and a slid-out pane spans the window's height or width. A tabbed group gets one strip button per pane — the front one full length, the others short — and a slid-out pane shows only that pane. A divider beside a slid-out pane resizes it, and the size is kept. The ribbon's pane button on an auto-hidden pane slides it out instead of closing it; its caption «×» closes it. Beside a right strip the window's own buttons stay whole and work.
- **Floating panes** are ordinary tool windows: the rest of the window keeps working while one is open (before, it acted as if a dialog were up).
- **Pulling a pane out:** a docked pane floats after a short drag of its caption (4 px, scaled with the display) wherever the pointer is — as the original — and the pointer shows the move cursor while the caption is held (new).
- Closing a pane that had the keyboard focus — by its caption «×», the pane menu's «Скрыть» or the ribbon — gives the focus back to the oscillogram, so the arrow keys move В1 again.

## Smaller
- ОМП: after «Кодировка», clearing and re-running ОМП finds its «КЗ фазы» flags again (it left them behind or added more) — #66.
- A kV / kA channel's units in the statistics rows were checked against the original: they already match (#86).

## Known differences
- A formula's `sin:` / `cos:` of an angle beyond about 5 million degrees uses the platform's sin / cos, not the original runtime's (#116).

## Downloads
One archive per platform, the program, its documents and licences (now also `LICENSE-intel-libm.txt`) at the archive's root: Linux x86-64, Windows x86-64 and macOS (universal).

**Full list of issues:** [milestone 0.5.0](https://github.com/dmytrobsp/fastview-rea/milestone/3).

## v0.4.0: FastView-REA 0.4.0

- Published: 2026-10-30T04:49:05Z
- Draft / prerelease: False / False
- Assets: `fastview-linux-x86_64.tar.gz` (8794107 bytes), `fastview-macos-universal.tar.gz` (10423635 bytes), `fastview-windows-x86_64.zip` (4989343 bytes)
- URL: https://github.com/dmytrobsp/fastview-rea/releases/tag/v0.4.0

### Notes

The first user feedback on v0.3.0 (#1–#3), a new record format, and display scaling done the original's way. Every change was checked against Fast View 5's binary and side by side in throwaway Windows VMs, and reviewed by an independent reviewer before it merged. Where FastView-REA now does better than the original on purpose, it says so in [docs/IMPROVEMENTS.md](https://github.com/dmytrobsp/fastview-rea/blob/v0.4.0/docs/IMPROVEMENTS.md).

## Display scaling (Windows) — #5, #6, #12
- At 125 %, 150 % or any custom scale the window paints one pixel per device pixel: text is crisp and waveforms, grid lines and frames are whole-pixel lines, as at 100 %. The oscillogram, lanes, fonts and diagrams keep their 100 % pixel sizes — as the original does.
- The ribbon, pane captions, tab strips, status bar, menus, tooltips and dialogs grow with the system scale, as the original's do (at 150 % the ribbon collapses the same groups on a small screen).
- On a second monitor at another scale, or after changing the scale without signing out, the window stays crisp and 1:1, where Windows stretches the original into a blur.
- **Windows 10 1507 / 1511** (before 1607) at more than 100 %: the oscillogram is crisp, but the ribbon, captions, menus and dialogs stay at their 100 % size (#85).
- **Once after the update:** at more than 100 % the window reopens smaller (and nearer the top-left) the first time, because older versions saved its size in scaled units.
- Ctrl + / − / 0 no longer zoom the whole interface (on any platform) — the original has no such zoom.

## Auto-hidden panes — #4
- A pane pinned to auto-hide stays out while the pointer rests on its strip button; it no longer opens and closes over and over.
- The strip button acts on the press. A click in a slid-out pane, on its strip button or on its caption keeps it out until you click elsewhere, and gives that pane the keyboard focus: Copy then copies its diagram, and the arrow keys stop moving В1 until you click the oscillogram — as in the original.
- No more constant repainting while a pane is out.

## «Кодировка» and quick analysis — #7
- After changing the record's encoding in «Параметры файла», quick analysis works again, and so does everything that named a channel: formulas (including ones computed before the switch), quick-analysis page picks, differential / R-X pairs, ОМП station channels and the vector diagram's angle reference follow their channel to its new name; levels and areas stay on their channel.
- Pasted lanes are re-decoded too; a renamed channel keeps its name.
- Renaming: an empty name brings the channel's file name back; a name that is another channel's file name is refused.
- The vector diagram's value cells stay empty until В1 has been placed, as in the original.
- A channel name that no longer exists gives the bare «Имя канала задано неправильно.».

## COMTRADE 2013 UTF-8 exports (e.g. Siemens SIPROTEC 7KE85) — #8
- A `.cfg` in UTF-8 (with a BOM, or valid UTF-8 at revision 2013) opens with correct names whatever the Display Encoding setting, without the BOM showing; its `.hdr` comment is read as UTF-8 too. The original shows such names as mojibake.
- Such a record is saved back in UTF-8, with its BOM.
- «Кодировка» on such a record offers its own encoding as a third entry and comes back to it without loss; 1251 / 866 show what the original shows.
- ADC codes are now right for channels in kV / kA (they were off by the unit multiplier) and for float exports with a tiny scale factor, rounded as the original.
- Large records open faster (one computation instead of two).

## Smaller
- In narrow windows the status bar hides the panes that don't fit.

## Downloads
One archive per platform, the program and its documents at the archive's root: Linux x86-64, Windows x86-64 and macOS (universal).

**Full list of issues:** [milestone 0.4.0](https://github.com/dmytrobsp/fastview-rea/milestone/1).

## v0.3.0: v0.3.0

- Published: 2026-10-25T18:29:48Z
- Draft / prerelease: False / False
- Assets: `fastview-linux-x86_64.tar.gz` (8558878 bytes), `fastview-macos-universal.tar.gz` (10010259 bytes), `fastview-windows-x86_64.zip` (4763508 bytes)
- URL: https://github.com/dmytrobsp/fastview-rea/releases/tag/v0.3.0

### Notes

**Full Changelog**: https://github.com/dmytrobsp/fastview-rea/compare/v0.2.0...v0.3.0

## v0.2.0: v0.2.0

- Published: 2026-10-24T12:41:53Z
- Draft / prerelease: False / False
- Assets: `fastview-linux-x86_64.tar.gz` (8525906 bytes), `fastview-macos-universal.tar.gz` (9927102 bytes), `fastview-windows-x86_64.zip` (4698271 bytes)
- URL: https://github.com/dmytrobsp/fastview-rea/releases/tag/v0.2.0

### Notes

**Full Changelog**: https://github.com/dmytrobsp/fastview-rea/compare/v0.1.0...v0.2.0

## v0.1.0: v0.1.0

- Published: 2026-10-22T17:56:10Z
- Draft / prerelease: False / False
- Assets: `fastview-linux-x86_64.tar.gz` (7423905 bytes), `fastview-macos-aarch64.tar.gz` (3893165 bytes), `fastview-macos-x86_64.tar.gz` (4044008 bytes), `fastview-windows-x86_64.zip` (3651253 bytes)
- URL: https://github.com/dmytrobsp/fastview-rea/releases/tag/v0.1.0

### Notes

**Full Changelog**: https://github.com/dmytrobsp/fastview-rea/commits/v0.1.0
