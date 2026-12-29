# The diagram windows in one style, display limits, the added time axis (#530–#533, #357)

Status: the layouts are **approved** by the maintainer («Будуй за твоїми лейаутами», 2026-12-29). Milestone 0.11.0.
Selecting channels by kind and quantity (#534) needs no design; its issue holds it.

The layouts, drawn for this work: [vector](2026-12-29-diagram-windows/vector.svg),
[frequency](2026-12-29-diagram-windows/frequency.svg), [circle](2026-12-29-diagram-windows/circle.svg),
[differential](2026-12-29-diagram-windows/differential.svg),
[oscillogram](2026-12-29-diagram-windows/oscillogram.svg) (a PNG of each beside it). Sizes in them are points at
100 %. The values in them are made up; small deviations are noted, not chased. Where a layout and this text differ, the
text holds.

## Intent (the maintainer's words, translated)

- "Remove the context menu on a right click in a diagram window completely, and move the missing functions into buttons,
  toggles or drop-downs, depending on the function" — in all four diagrams.
- In a docked pane: "at most four fields for the tables of voltages and of currents; with more channels, a side slider".
  In a window: "if there are so many channels that they do not fit the window's height, add sliders to the table that
  lacks room, or to both".
- "A toggle that shows and hides the channels' names at the ends of the arrows."
- "When the circle and differential diagrams are docked, a button that shows and hides the characteristics' panel beside
  the diagram."
- The circle's scale "by the channel: resistance – ohms, power – watts, both – both".
- "An added time axis", as a button in the «Створити» window; "give a choice of the zero".
- Limits: #533.

## Goals and non-goals

Goals: the four windows as drawn; no function of the menus or of the frequency settings dialog lost; the limits; the
axis.

Non-goals: the characteristic libraries and their Russian parameter names (#447); a docking change beyond the
characteristics panel; printing and the copied picture (below); the ribbon.

## 1. Shared by the four windows

**Which arrangement.** An outside window uses the *window* arrangement (toolbar with labels, side panel 340 wide at the
right). A docked pane uses the *docked* one (icons only, tables below the diagram). An outside window narrower than 640
uses the docked arrangement too.

**The toolbar.** 48 high in a window, 44 docked, a `line` under it; buttons 28 high, radius 6, the ribbon's faces (rest,
hover, pressed, checked). Order: drop-downs, a separator, toggles or number fields. A drop-down shows its icon, its
label with the current choice («Відлік: IA Л-1») and ▾. When the buttons do not fit the width they wrap to a second
row; nothing is cut off. Every button has a tooltip with its full name, above all the icons without labels. Without a
record the toolbar is disabled.

**Drop-down lists.** The pop-up menu of the program. «Канали» holds «Показати всі», «Приховати всі» and a check box per
channel with a sample of its line; it **stays open** while boxes are ticked and the two commands are used, and closes on
a click outside, Esc, or a click on its own button. The other lists close on a choice. A list longer than the window
has room for scrolls with a slider.

**No context menu.** A right click in a diagram, its toolbar or its panel does nothing. On the circle and differential
planes the right button's drag still draws the zoom rectangle; wheel and middle button stay as they are.

**The names of channels** at the arrow tips, or at visor В1 on the planes: a toggle, on by default. A name sits on a
white ground, in the channel's colour. A name that would cover another one moves along its circle or away from the
centre by up to two text heights; when that is not enough it is still drawn.

**Tables.** Rows as drawn; the header stays while the rows scroll; sliders as elsewhere in the program (8 wide in the
layout), the wheel over a table scrolls it. Whole rows only. When any of a panel's tables scrolls, all keep the slider's
gutter, so columns stay aligned. A name that does not fit is cut with «…» and its tooltip has it whole.
- Docked: at most four rows a table.
- Window: two tables share the height: each gets half, and what one leaves goes to the other.
- A table without channels is not drawn, header included.

**Fonts.** Inter for words. Roboto Mono for channel names (bold) and for every number, also inside a label.

**State.** The new options (names shown; characteristics panel shown) are options of the diagram like the others: №1's
are saved with the record, a copy's are its own. An old settings file gives the defaults, and an older version that
reads a new file ignores them.

**Printing and the copied picture** keep today's page: the diagram with all its rows below, no toolbar, no slider. Two
rules reach them as well: the names (when on) and the circle's scale by channels.

## 2. Vector (#530)

- Toolbar: «Канали» ▾, «Відлік» ▾ (absolute, or a channel), «Візир» ▾ (the record's visors, or В1 / В2 / В3) | «Значення»,
  «Назви», «Лише напрямок».
- The circle fills the room left of the panel; the angle labels stand outside it. The circles' values stand along the
  90° axis, volts above it and amperes below; a value that would touch its neighbour is left out (every second one).
  With no channel of a group shown, its values are left out.
- «Струми» holds the channels drawn on the currents' scale, «Напруги» the others, as the arrows' scales go today. A
  table's header ends with its scale, «I макс 5.0 А», in black italics. A row: a sample of the arrow (dashed for a
  current), name, value, angle.
- «Значення» off: the tables keep the names only.
- Fixes #482.

## 3. Frequency (#531)

- Toolbar: «Канали» ▾, «Візир» ▾, «Значення» ▾ (absolute; % of the fundamental, H1; % of the RMS) | «Періодів» and
  «Гармонік», number fields with arrows («T» and «H» docked). The settings dialog goes.
- A number field takes digits, Enter or leaving it applies, the arrows and the wheel step by one. The limits are those
  the dialog checked. A value outside them is marked in red while typed and falls back to the last good one on leaving.
- A chart per channel: its name with a swatch, bars with their values above, frequencies below; the bars' heights are
  scaled as today. Columns: as many as fit at 300 wide each, at most as many as there are channels; a chart is at least
  150 high; when they do not fit, a slider scrolls the charts. A slot too narrow for its value turns the value along the
  bar, as today.
- A click on a chart chooses its channel (an `accent` outline); the first one is chosen at the start.
- The panel (window): «Канали» with H1 and RMS of each, and «Гармоніки» of the chosen one: number, frequency, percent,
  value. The percent is of the norm chosen in «Значення», of H1 while absolute is chosen. Docked: only «Канали».

## 4. Circle and differential (#532)

- Toolbar: «Канали» ▾ (first «Створити пару…», which opens today's pair dialog, then the channels and the pairs), «Візири» ▾
  (the record's, or a pair), and on the circle «Значення» ▾ (none; Z, φ; R + jX) | on the differential «Значення»; both:
  «Між візирами», «Повернення», «Назви».
- **Characteristics**: the block's drop-down with the reload button beside it, then one row per characteristic (open /
  close, a check box in its colour, name) and the open ones' parameters with their fields. The property grid's keyboard
  and editing stay as they are; only its look and place change. The splitter above the plane goes.
- **Values** below the characteristics (window) or below the plane (docked).
- **Docked**: the toggle at the toolbar's right end shows the characteristics beside the diagram, 300 wide. The pane
  grows by that much towards the oscillogram and gives it back when they are hidden. If there is not enough room, or the
  pane is docked at the top or bottom, or shares its place with others that cannot grow, the panel takes its room from
  the diagram, down to 240 for the diagram. Hidden by default.
- **The plane**: the grid with a darker line every fifth cell and numbers there along the axes, the axes' names at their
  ends; the four edge labels go. Under it a footer: the value of a cell, then − + ◀ ▶ ▲ ▼. Sliders at its edges when
  zoomed, as today. Zone fills at an opacity of 0.10.
- **The circle's scale.** A shown channel in ohms, or an R / X pair, asks for ohms; a shown channel in VA for watts and vars.
  Both: ohms below the horizontal and left of the vertical axis, watts above and vars right of it, and both values of a
  cell in the footer. Nothing shown: ohms. The characteristics follow the ohm scale: without it they are not drawn and
  take no part in the scaling.

## 5. Display limits (#533)

- A channel's own drawing range exists (the rectangle zoom's window). The limits are that range set by numbers, for file
  and computed channels, and from now on saved with the record and an undo step, however it was set.
- The menu's two items stand after «Прямокутне збільшення». «Змінити…» needs an analog channel selected. «Скинути…» is
  there only when a selected channel has a range of its own.
- The window: a pair of fields per quantity among the selected channels (volts and kilovolts are one), filled from the
  channel whose range is the widest; the unit is that channel's shown one. A comma or a dot is taken as the decimal
  mark. OK is off until both are numbers and the upper is above the lower. OK sets the range of every selected channel
  of the quantity, in its shown values.
- What a range means after the channel's display changes (instantaneous / RMS / H1, primary / secondary, ADC counts):
  the curve must stay where it was in relation to the range; today's rules for the display mode are kept.
- The header shows `[lower, upper] unit` at its lower left while the channel has a range of its own, in place of the «↕»
  chip. In a combined lane each such channel shows its own beside its value. Too long: smaller, then cut, with a tooltip.
- «Повернути до початкового розміру» still resets both the range and the height.

## 6. The added time axis (#357)

- The «Створити» window has one more page, «Вісь часу»: name, units (those of the main axis' menu), zero, place (below the
  selected channel, or at the end). «Додати» makes a row and closes the window. Several axes can exist.
- The row is 64 high, its name in the panel in bold, the ruler with ticks on both sides of the line and values under it. It
  is a lane like the others: dragged by its grip, selected, hidden, deleted, printed, undone, saved with the record. It
  takes no part in combining, in the height commands or in Ctrl+A.
- **Zero**: as the main axis; the record's start; the trigger; visor В1, В2 or В3. With a zero other than the main axis' the
  ticks start from it to both sides, so 0 is always a labelled tick, and a visor's axis moves with it. With absolute time
  there is no zero to choose. A visor that is not shown: the axis keeps its last place.
- A right click on the row: units, zero, rename, delete.

## Constraints

- AGENTS.md's hard rules. Interface texts in Ukrainian and English. Every colour from `theme.rs`. Sizes through `dpi`.
- An outside window cannot let a menu past its edge (#439), so its lists scroll within it.
- `popmenu` and `widgets/` point down only (the layer test).

## Verification

UNIT: the arrangement chosen by width and place; the tables' shares; wrap of the toolbar; each menu command of today
reachable from the toolbar; a right click opens nothing; the scale rule; the limits' fill, checks, save, undo; the axis'
ticks for every zero. Headless pictures of every state in the layouts at 100 % and 165 %. VM: a clone run of the four
windows docked and outside before the milestone ends.

## Decided, guessed, open

Decided by the maintainer: the layouts and what "Intent" says. **Guessed by the controller, told to the maintainer**:
printing keeps its page; docked characteristics hidden at the start; names on at the start; 640 as the narrow limit;
limits saved and undone; zones left out without the ohm scale; the list of zeros. Open: nothing that stops the build.
