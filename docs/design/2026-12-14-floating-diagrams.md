# Diagram windows outside the program, and several diagrams of one type (#156)

Status: **approved** by the maintainer on 2026-12-15 ("Так, затверджую, починай"). Milestone 0.9.0. Draft 1 was read
by a fresh builder; its findings and the maintainer's answers are folded in.

Parts of this design were superseded on 2026-12-16 / 17 by its two last sections, "Changes after the maintainer's
test" and "Further answers": decisions 4 (owned windows), 5 (the main caption kept active), 11 (the ▾ menus), 13 for
copies (a copy of instance 0), 14 (numbers never reused) and 15 (the toggle button); in the Model, "instance 0" is
diagram №1, whichever diagram holds that number, and a new copy is clean; the outside window is a full window, not an
owned one. Where they differ, the last sections hold.

## Intent (the maintainer's words, translated)

"Make it possible to move the diagram windows outside the program": a diagram popped out of the main window into a
window of its own, and several diagrams of each type at once (#156, filed 2026-11-01).

## The maintainer's decisions (2026-12-14 / 12-15)

**What and how**
1. **What goes outside:** only the diagrams, the four types (frequency, vector, circle, differential) and their extra
   copies. Record windows stay in the main window.
2. **Dragging:** drag a diagram's caption out of the main window and it becomes its own window; drag that window back
   onto the main window and it docks. A double click toggles.
3. **No in-window floating any more.** Every floating diagram is a separate Windows window. A diagram is either
   docked (with auto-hide as today) or outside.
4. **The outside window:**
   - it has only the system title bar, with the diagram's name, and no caption of ours inside;
   - it is owned by the main window: always above it, minimised with it, no taskbar button of its own, closed with it;
   - its ✕ hides the diagram (the first of a type) or removes it (an extra copy), like the ✕ of a docked pane.
5. **The main window's caption** stays drawn active while an outside diagram has the focus, as a main
   window does with its own tool windows.

**Inside an outside window**

6. **Dialogs.** The diagram's dialogs (channels, pairs, …) open in the main window.
7. **Context menu.** It opens in the outside window and may be clipped by a small window.
8. **Shortcuts.** The program's shortcuts (Ctrl+C picture, Ctrl+V, Ctrl+S, Ctrl+P, the visor keys) work while an
   outside window has the focus.
9. **Dropping channels.** Channels dragged from the oscillogram onto an outside diagram are added, as on a docked
   one.
10. **While a dialog is open,** outside windows stay where they are but are disabled.

**Several diagrams of one type**

11. **Making a copy.** In a wide ribbon, a small ▾ under each diagram button opens "+ ще одна" and the list of that
    type's copies. In a narrow ribbon the «Діаграми» drop-down has the same items.
12. **Where it appears.** A new copy opens in the same group as the type's first diagram, as a tab beside it.
13. **Settings.** Each copy has all its own settings: channels, scale, view, options, characteristic.
    - A copy's options belong to it and are not written to the record's file.
    - The first diagram of a type takes them from the record, as today.
14. **Names.** "Векторна діаграма", "Векторна діаграма 2", … Copies keep their numbers: closing «2» leaves «1»
    and «3».
15. **The type's ribbon button** is on while any diagram of the type is shown. A click hides them all, or shows them
    all when none is shown.
16. **Visors.** By default every diagram follows the record's visors, as today. Each diagram can choose another:
    - a vector or frequency diagram picks one of the record's visors;
    - a circle or differential diagram, which uses a pair, picks the pair (e.g. V2 / V3).

    No new visors are made.
17. **The record shown:** the active record, as today.
18. **Printing:** each diagram on its own page.

**Limits**

19. **Nothing is remembered between runs,** neither outside windows nor extra copies. After a restart there is one
    diagram of each type, all inside the main window.
20. **Windows only in 0.9.0.** Outside windows are made on Windows only. On Linux and macOS a diagram floats inside the
    program as it does today.
21. **A maximised main window:** a drag cannot leave it, so the double click takes a diagram outside.
22. **Monitors with different display scales:** a diagram outside on a monitor with another display scale than the
    main window is drawn scaled (correct, slightly soft). This is accepted as a known limit.

## Research (summary; sources at the end)

- **No ready solution.** No egui docking crate tears a tab off into a native window and docks it back (egui_dock
  #202 open, PR #203 closed; egui PR #3172: "no drag and drop between viewports"). The working model is Dear ImGui's
  Win32 docking backend:
  - the window is owned at creation;
  - the source window keeps the mouse capture, so positions outside it can be read;
  - a pass-through dragged window.
- **egui 0.29 viewports.** `show_viewport_immediate` fits: its callback may borrow `&mut App`, while the deferred kind
  needs App behind a mutex. With the glow backend this project builds, one GL context and one painter serve all
  windows. The project already shows one immediate viewport, the splash.
- **Things to design around** (most of them found by the builder's read of draft 1, with code references in its
  notes):
  - **Ownership.** egui exposes no owner or parent.
  - **Taskbar button.** winit marks every unowned window `WS_EX_APPWINDOW` and rewrites that style on state changes.
  - **Window creation failure.** egui panics if an immediate viewport's window cannot be created.
  - **A viewport not shown in a pass is destroyed,** so each hide and show recreates the window.
  - **Shared per-frame lists.** The main window's per-frame lists and its input-driven state are filled from whichever
    window's pass runs.
  - **Mixed display scales.** One egui zoom serves every window.
  - **Vsync.** Each immediate window waits for vsync on its own (egui #5836).
  - **Crash on close.** A crash on closing a viewport is reported on some Intel drivers (egui #4842).

## Model

### Diagram instances

- **Identity: `PaneId { kind, n }`.**
  - `kind` is the type; `n` is 0 for the first diagram of the type, then 1, 2, … for copies, never reused within a
    run (decision 14).
  - `PaneId` replaces `Pane` / `docking::Unit` wherever a specific pane is meant: the dock layout, rects, strips,
    tab order, every per-frame list, the egui ids, the open menu and dialogs, print pages and copy focus.
  - **Workspace keys** stay as today for `n = 0`: spelled out by hand, never derived from `Debug`. The legacy
    workspace read keeps working; copies are never stored.
- **`DiagramInst`, one per instance.** It holds:
  - the view: zoom, pan, geometry, toolbar rects;
  - the type's options;
  - the characteristic state of circle and differential diagrams (library block, chars, selection), each instance
    its own, so `switch_diagram`'s swapping goes;
  - the visor choice;
  - for copies, the channel choice per record.
- **Instance 0 behaves exactly as today:**
  - it reads and writes the record's options and channel choices (`ChanView.on_vector / on_circle / on_freq`,
    `Doc.dif_pairs`, `Doc.rx_pairs`, the `.set` sections);
  - `track_settings` sees only instance 0.
- **A copy:**
  - it starts as a copy of instance 0's current state: options, view, characteristic, and channels for the active
    record;
  - for any other record it starts from that record's instance-0 choice the first time it shows it;
  - changing it never marks a record modified.
- **The visor choice (decision 16).** "Follow the record" (today's behaviour), or a fixed visor (vector, frequency)
  or a fixed pair (circle, differential). It is set from the diagram's context menu. A fixed visor the record does
  not have falls back to "follow".
- **Printing (decision 18).** The print plan has one page per shown diagram instance, each rendered from its own
  `DiagramInst`. The copied picture comes from the focused instance.

### Places

- `Place` is **Docked**, **AutoHide** or **Outside** (decision 3).
- **Today's Floating** survives only as the fallback for Outside where outside windows are not made:
  - Linux and macOS (decision 20);
  - embedded viewports (the software runner, headless tests);
  - a failed window creation (below).
- **Outside is never saved.** The workspace stores the place the diagram docks to.

### The outside window (Windows)

- **Shown each pass.** For every Outside group, the root's `frame_ui` calls `ctx.show_viewport_immediate` each pass,
  in place of today's floating loop in `diagram_panes`. Each group has a stable `ViewportId`. The body is the existing
  `unit_body` in a `CentralPanel`, with the tab strip when the group holds several diagrams.
- **Builder.** A creation-time snapshot: title, position, size, `.with_taskbar(false)`, `.with_active(false)` on
  creation. Later changes go as viewport commands (title, position, size). Nothing that recreates the window is
  changed.
- **Finding the HWND.** Take the thread's top-level windows before and after the first `show_viewport_immediate`;
  the new one is the group's. Keep a map from ViewportId to HWND, and re-check it each pass.
- **Ownership** is decided in the spike (unit 0):
  - **(A)** `SetWindowLongPtrW(GWLP_HWNDPARENT, main)`, a `SetWindowPos` frame change, `WS_EX_APPWINDOW` cleared, and
    the style re-asserted each pass;
  - **(B)** a patched egui-winit (`[patch.crates-io]`) that passes winit's `with_owner_window`, so the window is owned
    at creation (`WS_POPUP`, no taskbar style).

  The spike tries (A) first and switches to (B) if the taskbar button comes back.
- **The subclass of the outside window** turns Win32 messages into events for a pure state machine:
  - `WM_NCLBUTTONDBLCLK` on the caption means dock back, instead of maximising;
  - `WM_ENTERSIZEMOVE` / `WM_MOVING` / `WM_EXITSIZEMOVE` drive the drag back;
  - `WM_CLOSE` (✕, Alt+F4) means hide or remove (decision 4);
  - `WM_NCACTIVATE` keeps the main caption active (decision 5; replaced by #423: the main caption goes inactive);
  - `WM_SETCURSOR` with HTERROR and a button down (a press while disabled): the dialog comes forward (decision 10,
    #433);
  - `WM_NCLBUTTONDOWN` on the title bar: the drag runs without Windows' snap while the main window touches a screen
    edge (#432).

  The events feed the state machine, so the state machine is unit-tested headless.
- **Keys (decision 8).** The program's key handling (`handle_keys` and the shortcut table) runs in the child's pass on
  the child's input, with the root's shortcut state. egui-winit's Copy / Paste events in the child are routed the same
  way. The main window's key corrections (`winkeys`) are not reused: the child's pass applies its own.
- **Menus (decision 7).** A diagram's context menu opened in an outside window is drawn in that window's pass, in its
  coordinates, and kept inside the work area of the monitor that window is on, at that window's scale (#436).
- **Dialogs (decision 6).** A diagram's dialogs open in the main window.
- **Per-window lists.** Every per-frame list (`pane_canvas`, `drop_targets`, `pane_tab_rects`, `pane_grid`,
  `canvas_memo`, `dock_rects`, the copy-focus match, the drag cursor) is kept per viewport. A press in the main
  window never matches an outside window's rects. The "one more frame after input" rule also covers the child's input.
- **Channel drop (decision 9).** The oscillogram's channel drag ends over an outside window when the pointer, read in
  screen coordinates, is over that window's drop targets.
- **Dialogs and the rest (decision 10).**
  - While any modal dialog of ours is up, outside windows are disabled (`EnableWindow(FALSE)`) and stay where they are.
    A press on a disabled outside window brings the dialog forward (the main window's last active popup: a system
    dialog it owns, or the main window with our dialog in it): restored if the main window is minimised and activated
    when another window is in front; when it already is in front, a system dialog's title bar flashes and our
    dialog's caption goes grey and back four times, 70 ms each (the main window's title bar is our own, so the
    system's flash would not show there) (#433).
  - System dialogs (open, save, print, folder) are always owned by the main window, never by an active outside window.
- **Window creation failure.** The first creation for a group is guarded. The spike finds a way to detect a failed
  window without egui's panic (for example, create through a probe pass). If no safe guard exists, outside windows
  are switched off for the run and the group floats in-window. A session with unsaved records must never crash for
  this.
- **Hide and show.** A hidden diagram's window is destroyed; showing it again makes a new window. The ownership and
  the map are re-applied.

### Dragging out and back (Windows)

- **Out.**
  - A caption drag in the main window whose pointer leaves the main window's client area switches the group to
    Outside, at the pointer minus the grab offset.
  - The main window keeps the mouse capture winit took at the press. While the button is held, each pass moves the
    new window with `OuterPosition`. The button-up, which arrives at the main window, ends the drag.
  - Ctrl held keeps today's no-dock rule.
- **Back.**
  - The user drags the outside window by its title bar, which runs Windows' own move loop.
  - During the move, the smart-docking markers show over the main window.
  - When the move ends, a pointer over a marker docks the diagram there; otherwise it stays outside.
  - A click on the title bar without a move never docks.
  - The pointer and Ctrl are read from Win32 during the move.
- **Markers above the dragged window.** An owned window is always above its owner, so markers painted in the main
  window would be hidden under the dragged one. The markers are shown in their own small owned, topmost, no-activate
  windows. The spike checks that the main window repaints during the
  move. If it does not, the marker windows are driven from the subclass.
- **Double click (decision 2):**
  - on a docked diagram's caption it takes the diagram outside;
  - on an outside window's title bar it docks the diagram back where it was docked last.
- **Mixed display scales.** A drag across monitors of different display scales may land the window off by the scale
  ratio. The window is placed from the screen position of the pointer read through Win32, not through egui's converted
  points. The rest is the accepted residual (decision 22).

### Performance

Every mouse move over an outside window repaints the main window too, and each window waits for vsync. The spike
measures:
- the idle frame;
- the drag-out;
- 1 and 3 windows outside.

If it is sluggish, set `NativeOptions::vsync = false`; DWM composites windows anyway, and the program repaints only on
demand.

## Verification

- **Headless.**
  - the instance model and the state machine (subclass events in, places and commands out);
  - the per-window lists;
  - keys routed from a child pass;
  - the fallback float;
  - nothing saved;
  - instance 0 unchanged against today's tests.
- **A Hyper-V clone with the host's GPU (`FV_GPU=1`),** on the clone's screen, never the maintainer's:
  - one taskbar button after 3 minimise / restore cycles, Win+D and Alt+Tab;
  - above the owner;
  - zoom, pan and menus;
  - Ctrl+C / Ctrl+V and Alt+F4;
  - a system dialog opened while an outside window is active;
  - closing the main window with windows outside;
  - 50 dock / undock and 50 ribbon hide / show cycles;
  - drag out, drag back to each marker (a shot showing the marker visible), the double click;
  - the frame times.
- **Clones.** Each GPU clone is about 7 GB of overlay with 4 GB of RAM, at most three at once. The spike checks
  whether one GPU partition serves two clones, before an implementer and a reviewer need clones at the same time.
- **The maintainer** looks at the result on their own monitors, including mixed scales.

## Units

0. **spike (throwaway, most capable model).** Outside on today's four diagrams behind `FV_OUTSIDE=1`: the double
   click out and back, ownership (A, then B if needed), the taskbar across minimise / restore and Win+D, the
   main-window repaint during the move loop, marker windows above the dragged one, a failed-creation guard, Ctrl+C in
   the child, and the frame times.
   - **Go / no-go,** written in its report:
     - *go* when ownership, the taskbar, the repaint and the guard all work;
     - *no-go* means the maintainer chooses: drag-back by double click only, or a later milestone.
   - Its code is not merged; its findings set units 3–4.
1. **instances-a (identity, mechanical).** `PaneId` with `n = 0` only, every key and list per PaneId, workspace keys
   unchanged.
   - Acceptance: the whole suite green; an old workspace (four-unit and legacy) restored and stored back identical;
     `.set` round trips unchanged; the default layout's window dump pixel-identical.
2. **instances-b (per-instance state).** `DiagramInst`: views, options, characteristic state without
   `switch_diagram`, the visor choice, copies' channels, print pages and copy per instance, and a test constructor for
   copies.
   - Acceptance: two circle instances with different blocks, zoom and options stay apart across frames and record
     switches; instance 0's `.set` and print pages unchanged; a copy never marks a record modified.
3. **more-diagrams.** The ribbon ▾ under each diagram button and the narrow drop-down items ("+ ще одна", the list of
   copies), the new copy as a tab beside the first, the names and numbers, ✕ removing a copy, the type button's state
   and click (decision 15), the visor choice in the context menu.
   - Acceptance: the decision list 11–16 each as a test, in uk and en.
4. **outside.** Outside windows on Windows per the spike: ownership, the subclass and its state machine, close and
   Alt+F4, the main caption kept active, modal disabling, system dialog ownership, keys, menus per window, per-window
   lists, the creation guard, the fallback float elsewhere.
   - Acceptance: the headless state-machine tests, then the clone list above minus dragging.
5. **outside-drag.** Drag out under the pointer, drag back with the marker windows, the no-move click, Ctrl, the
   channel drop onto an outside diagram, the maximised case.
   - Acceptance: the drop decision as a pure function, tested headless; the clone drag scenarios.
6. **docs.** IMPROVEMENTS.md (the feature and its limits), ACCEPTED-DIFFERENCES.md (mixed display scales, accepted on
   2026-12-14).

Units 1–3 do not depend on the spike and can start beside it (2 after 1, 3 after 2); units 4 and 5 after the spike's
go; unit 6 last.

## Sources (opened during the research, 2026-12-14)

- egui 0.29.1 `viewport.rs`: https://docs.rs/egui/0.29.1/src/egui/viewport.rs.html
- egui PR #3172 (multi-viewports): https://github.com/emilk/egui/pull/3172; tracking issue #3556:
  https://github.com/emilk/egui/issues/3556
- egui #5836 (vsync per immediate viewport): https://github.com/emilk/egui/issues/5836; #4963:
  https://github.com/emilk/egui/issues/4963; #4842 (crash closing a viewport): https://github.com/emilk/egui/issues/4842;
  #3959 (window recreation): https://github.com/emilk/egui/issues/3959
- egui_dock #202: https://github.com/Adanos020/egui_dock/issues/202; PR #203:
  https://github.com/Adanos020/egui_dock/pull/203
- Dear ImGui, Multi-Viewports: https://github.com/ocornut/imgui/wiki/Multi-Viewports (and the docking branch's
  `backends/imgui_impl_win32.cpp`)
- winit 0.30 Windows platform options: https://docs.rs/winit/0.30.13/src/winit/platform/windows.rs.html
- Microsoft: Window Features (owned windows): https://learn.microsoft.com/en-us/windows/win32/winmsg/window-features;
  The Taskbar: https://learn.microsoft.com/en-us/windows/win32/shell/taskbar; SetWindowLongPtrW:
  https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-setwindowlongptrw
- Raymond Chen, "A window can have a parent or an owner but not both":
  https://devblogs.microsoft.com/oldnewthing/20100315-00/?p=14613

## Changes after the maintainer's test of the 0.9.0 build (2026-12-16)

- **Replacing decision 4 (owned windows):** an outside diagram window is a full window of its own: its own taskbar button
  (grouped with CASTOR's), its own minimise / maximise, minimised on its own, Windows' snap (dragged to a screen edge it
  takes half the screen), and it is NOT kept above the main window: activating the main window (or opening a dialog, a
  menu, the File menu there) brings the main window and its dialogs on top. It still closes with the program. Its title
  bar is white (light), not following the Windows theme.
- **A double click** toggles out / back only when both clicks land on the same caption or tab; two quick clicks on
  different tabs are two clicks.
- **Replacing decisions 11, 13 (for copies), 14 and 15 (the ribbon):** a diagram button is no longer a toggle and the ▾
  menus go. A click shows the type's first diagram when no diagram of the type is shown; any further click adds a new
  copy. A new copy is clean (default options, no channels chosen, the visors followed), takes the lowest free number
  («Векторна діаграма 2» again after it was closed), and opens as a tab beside its type. Diagrams are closed by their ✕.
  The narrow ribbon's «Діаграми» drop-down has the same buttons with the same rule.
- **The channel context menu with several diagrams of a type:** «Відображати на … діаграмі» becomes a submenu listing
  every diagram of that type with its check mark; with one diagram it stays one item. (Since 0.12.0 a list beside the type's
  button, #644.)
- **Circle and differential diagrams:** circles, characteristics and points are clipped to the grid area. A right-button
  drag draws a zoom rectangle (a right click without a drag still opens the menu); a middle-button drag pans.

### Further answers (2026-12-16 / 12-17), replacing parts of the section above

- **A diagram button:** the first click shows a diagram of the type when none is shown. While any diagram of the type
  is shown, a click always adds a new clean copy. This applies also when the shown diagram is not №1, and also when the
  type's group is auto-hidden; such a group slides out first.
- **Numbers are always 1…N, with no gaps.**
  - Closing a diagram renumbers the ones after it: close №1 of 1, 2 and №2 becomes №1; close №2 of 1, 2, 3 and №3
    becomes №2.
  - A new diagram takes N + 1.
  - Names follow the numbers: «Векторна діаграма» for №1, «Векторна діаграма 2» for №2, and so on.
  - This replaces "the lowest free number".
- **All diagrams are equal in use.** Every diagram has the same menus, the same channel submenu entry, and the same
  close / hide behaviour.
  - «Скрыть» in a diagram's menu closes it, as its ✕ does.
  - No diagram is hidden-but-kept.
- **The record's saved choice belongs to diagram №1, whichever diagram holds that number.** This is the record's
  per-type channel choice: `on_vector / on_circle / on_freq`, the circle and differential pairs, and the `.set`
  sections. It is edited by the «Канали» dialog's columns.
  - №1 reads and writes that choice, and `track_settings` sees it, exactly as instance 0 did before.
  - When №1 closes and №2 becomes №1, the new №1's own choice becomes the record's saved choice. Where it differs, the
    record is marked modified.
  - The workspace stores №1's place and options, as it stored instance 0's before. The other diagrams are not stored.
- **Main window caption (replacing decision 5):** while an outside diagram window has the focus, the main window's
  caption is drawn inactive, as Windows does.
- **A maximised outside window:** a double click on its title bar restores its size, as in Windows. On a restored
  outside window it docks the diagram back, as before.
- **Raising (built in #423):** the main window is raised above the outside windows on a click in it. A press that
  starts a drag does not raise it, and neither do keys. It is also raised when a dialog of ours, or a system dialog,
  comes up there. The dock markers' windows are topmost and not owned.
- **The visor keys in an outside window (decision 8, as built in the final fixes):** while an outside diagram window has
  the focus, the visor keys act on the active record's view as if the view had the focus. A docked diagram with the
  focus does not take them.
- **Windows' snap and the edge markers (#432, the maintainer's choice, 2026-12-21):** Windows 11 shows its edge
  snap preview once the pointer is within about 72 px of a screen edge (measured at 100 %), so the edge markers of a
  main window that touches a screen edge lie in that zone and both previews would show at once. Windows decides
  whether a drag snaps when the drag starts. So while the main window touches a screen edge (maximised, or its
  client's left, right or top edge within 150 px, grown with its scale, of its monitor's), an outside window's
  title bar drag runs without Windows' snap: its maximise box is taken away at the press (it greys out during the
  drag) and given back when the move loop returns. Otherwise the drag snaps as before; Win+arrows always snap. On
  several monitors, the main window's own monitor edges decide (each client edge against the monitor at that edge),
  for drags on any monitor.
