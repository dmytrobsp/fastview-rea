# The diagram windows in one style, display limits, the added time axis (#530–#533, #357)

Status: **approved** by the maintainer on 2026-12-29 (the layouts: «Будуй за твоїми лейаутами»; the answers for the
builder: «Так, згоден з усіма рекомендаціями»). Milestone 0.11.0.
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
In a narrow table the name gives way first, down to its sample and «…», before any number is cut. The number columns are as
wide as fixed widest samples need, not the values of the moment, so they do not jump as a visor moves (#481).
The scale in a header gives way like a number: fewer digits, then «…» beside its name. Where a phasor reads 0 its angle is «—» (#703).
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
  Where that norm is 0, or only the rounding of the others, there is no percentage: «—», and no bar (#622).
  Nor is there one of a fundamental that is no more than what the frequency correction leaves of the other harmonics: its window
  ends between two samples, and the part there is interpolated by a straight line, so a second harmonic alone had a
  fundamental of some ten thousandths of it, and percentages in hundreds of thousands (#660). The limit goes by the sharpest bend
  of the channel in the window; of a second harmonic it is 0.34 % at 20 samples a period and 0.006 % at 80. The absolute values are as they were.
  Likewise any value read on the screen that is only the rounding of its computation (below 1e-9 of the channel's
  samples in the window; a Max or a Min, of its range too) reads 0, and a number that does not fit its room has fewer digits or «…», never a cut one (#695).
  Over missing samples no diagram has a value: «—», no bar, no arrow, no point of a path (#587; [comtrade.md](../comtrade.md)).

## 4. Circle and differential (#532)

- Toolbar: «Канали» ▾ (first «Створити пару…», which opens today's pair dialog, then the channels and the pairs), «Візири» ▾
  (the record's, or a pair), and on the circle «Значення» ▾ (none; Z, φ; R + jX) | on the differential «Значення»; both:
  «Між візирами», «Повернення», «Назви».
- **Characteristics**: the block's drop-down with the reload button beside it, then one row per characteristic (open /
  close, a check box in its colour, name) and the open ones' parameters with their fields. The property grid's keyboard
  and editing stay as they are; only its look and place change. The splitter above the plane goes.
  At the start every characteristic is closed (the maintainer, 2026-12-29; the layout draws the first one open).
- **Values** below the characteristics (window) or below the plane (docked).
- **Docked**: the toggle at the toolbar's right end shows the characteristics beside the diagram, 300 wide. The pane
  grows by that much towards the oscillogram and gives it back when they are hidden. If there is not enough room, or the
  pane is docked at the top or bottom, or shares its place with others that cannot grow, the panel takes its room from
  the diagram, down to 240 for the diagram. Hidden by default.
- **The plane**: the grid with a darker line every fifth cell and numbers there along the axes, the axes' names at their
  ends; the four edge labels go. Under it a footer: the value of a cell, then − + ◀ ▶ ▲ ▼. Sliders at its edges when
  zoomed, as today. Zone fills at an opacity of 0.10.
- **«Показати все»** (0.12.0, [#699](https://github.com/dmytrobsp/fastview-rea/issues/699)), the first button of the footer: all
  that is drawn comes into the plane, the loci and the characteristics that show, in the middle, with a margin of 6 %. A cell keeps a
  round value, so here it is up to 1.4 times larger or smaller than the usual one (with ohms and watts together up to twice).
  «−», «+» and the wheel go on so; with both scales the ohms' value alone stays round then. A page smaller than the window
  shows all that the window does, in a larger value for its cell, which need not be round. A characteristic without an end counts up to its own points. In a
  narrow pane the seven buttons give up to a fifth of their width to the value of a cell.
- **The circle's scale.** A shown channel in ohms, or an R / X pair, asks for ohms; a shown channel in VA for watts and vars.
  Both: ohms below the horizontal and left of the vertical axis, watts above and vars right of it, and both values of a
  cell in the footer. Nothing shown: ohms. The characteristics follow the ohm scale: without it they are not drawn and
  take no part in the scaling.

## 5. Display limits (#533)

- A channel's own drawing range exists (the rectangle zoom's window). The limits are that range set by numbers, for file
  and computed channels, and from now on saved with the record and an undo step, however it was set.
- The menu's two items stand after «Прямокутне збільшення». «Змінити…» needs an analog channel selected. «Скинути…» is
  there only when a selected channel has a range of its own.
- The window has no line about the number of channels or the widest limits, though the layout shows one (the maintainer,
  2026-12-29).
- The window: a pair of fields per quantity among the selected channels (volts and kilovolts are one), filled with the
  greatest upper and the smallest lower end of all their ranges (the maintainer, 2026-12-31, #629; before, the range of
  the channel with the widest one); the unit is the shown one of the channel whose end is the larger number. A comma or a
  dot is taken as the decimal mark. OK is off until both are numbers and the upper is above the lower. OK sets the range
  of every selected channel of the quantity, in its shown values.
- What a range means after the channel's display changes (instantaneous / RMS / H1, primary / secondary, ADC counts):
  the curve must stay where it was in relation to the range; today's rules for the display mode are kept.
- The header shows `[lower, upper] unit` at its lower left while the channel has a range of its own, in place of the «↕»
  chip. In a combined lane each such channel shows its own beside its value. Too long: smaller, then cut, with a tooltip.
- «Повернути до початкового розміру» («…стану» since 0.12.0, and the only way to drop the range beside «Lim.») still resets both the range and the height.

## 6. The added time axis (#357)

- The «Створити» window has one more page, «Вісь часу»: name, units (those of the main axis' menu), zero, place (below the
  selected channel, or at the end). «Додати» makes a row and closes the window. Several axes can exist.
- The row is 64 high, its name in the panel in bold, the ruler with ticks on both sides of the line and values under it. It
  is a lane like the others: dragged by its grip, selected, hidden, deleted, printed, undone, saved with the record. It
  takes no part in combining, in the height commands or in Ctrl+A.
- **Zero**: the record's start (the main axis' zero); the trigger; visor В1, В2 or В3. With a zero other than the start the
  ticks start from it to both sides, so 0 is always a labelled tick, and a visor's axis moves with it. With absolute time
  there is no zero to choose. A visor that is not shown: the axis keeps its last place.
- A right click on the row: units, zero, rename, delete.

## Constraints

- AGENTS.md's hard rules. Interface texts in Ukrainian and English. Every colour from `theme.rs`. Sizes through `dpi`.
- An outside window cannot let a menu past its edge (#439), so its lists scroll within it.
- `widgets/` points down only (the layer test).

## Verification

UNIT: the arrangement chosen by width and place; the tables' shares; wrap of the toolbar; each menu command of today
reachable from the toolbar; a right click opens nothing; the scale rule; the limits' fill, checks, save, undo; the axis'
ticks for every zero. Headless pictures of every state in the layouts at 100 % and 165 %. VM: a clone run of the four
windows docked and outside before the milestone ends.

## Decided, guessed, open

Decided by the maintainer: the layouts and what "Intent" says. **Guessed by the controller, told to the maintainer**:
printing keeps its page; docked characteristics hidden at the start; names on at the start; 640 as the narrow limit;
limits saved and undone; zones left out without the ohm scale; the list of zeros.

A fresh builder read the design on 2026-12-29. Its findings are answered below; where the answers and the text above
differ, the answers hold.

## Answers for the builder

### Decided by the maintainer

«Так, згоден з усіма рекомендаціями» (2026-12-29).

1. **A pane docked at the top or bottom** (the frequency diagram is, by default, 200 high): the tables stand beside the
   diagram, not below it. The chart's least height gives way to the room there is.
2. **A diagram pulled out for the first time** opens at 1080 × 720, no larger than the screen's work area; later at its own
   last size. (Today it takes the docked size, which would show the narrow arrangement.)
3. **A record without saved settings** shows the vector diagram's values and the circle's «Z, φ». (Today both are off.)
4. **"Characteristics shown"** is kept in the program's settings, not in the record: else the pane would change its width when
   records are switched, and the toggle would mark the record modified.
5. **Limits in a combined lane** are the whole lane's: it draws one common range, and the rectangle zoom already acts on the
   group. One bracket, in the bottom row.
6. **A right click does nothing** also on the plane's sliders and on the parameters.

### Decided

**Windows and docking**
- The arrangement of an in-window floating pane (Linux, macOS, a window that could not be made) follows its width, as an
  outside window's does.
- The growth for the characteristics is never stored. In each frame the group's shown size is its base extent plus 300
  while its front tab is a plane with the characteristics shown; a drag of the divider stores the size less the growth.
  A size egui kept from an earlier drag must not win over it. It grows only at the left or right edge, where the slot spans
  its width, and leaves the documents their least width. When 240 for the diagram and 180 for the panel do not fit, the
  toggle is disabled and its tooltip says why.
- A low docked pane: the diagram keeps at least 120; the tables lose rows first, then go.
- The faces of the ribbon's buttons move to `widgets/`, re-exported by the ribbon.
- The drop-down lists are a list of their own on the pop-up menu's frame and placing: fixed commands on top, a scrolling
  part, a stay-open flag, a mark with a line sample. A click on its own button closes it and does not reopen it, also with
  press and release in one pass.
- Without a record the vector and frequency toolbars are disabled; on the planes only «Канали», «Візири», «Значення»,
  «Між візирами» and «Назви» are.
- A label in a button is cut at about 160 with «…» and a tooltip. Black italics: Inter has no italic face among the bundled
  fonts, so the whole scale text is Roboto Mono Italic.
- A press on the toolbar or a table gives the focus to the pane, on the diagram to the diagram, on the parameters to their
  grid. Channels dropped anywhere in the pane but the toolbar are taken; the differential one takes none, as today. The
  wheel over a plane's toolbar still moves the plane, except over a list.

**The page**
- The painters of the page and the copied picture part from the screen's **before** the screen changes. Their hashes may
  change for the names and for the circle's scale only.
- `write_block` empties its whole section, the options of the plane too: it must keep the option keys. This loses
  today's three options already; the test covers them with the new one.
- New keys default to on when they are missing.

**Vector**
- Only currents are dashed, as in the tables. «Лише напрямок» hides the values at the circles. An arrow of almost no length
  gets no name. The value cells stay empty until В1 is placed, as today.

**Frequency**
- «Гармонік» follows down when fewer «Періодів» lower its maximum. The harmonic's number is bin / periods. The chosen chart
  is kept by its channel's name; when that is hidden, the first one is chosen. The norm chosen for percent survives a switch
  to absolute.

**Planes**
- Without the ohm scale no characteristic is drawn, and neither of their extents counts.
- The grid is drawn from the origin's phase, so the axes lie on its lines also after a rectangle zoom; numbers through
  `fit_num`; an axis out of view leaves its numbers at the nearest edge.
- An R / X pair's name stands at its В1 point. No name before В1 is placed or with the point outside the plot.
- With «Значення» off the table keeps the names. In a window the values take their rows, up to half the height; the
  characteristics take the rest.

**Limits**
- Kept and saved in the units of the channel's stored samples with the display mode they were set in, converted on
  reading; written with full precision. The curve must be the same after primary / secondary, ADC counts, saving and
  reopening.
- Computed channels get the field too; a pasted lane not merged yet does not. The reset covers computed channels.
- They belong to the view's undo state, not to the record's step: undoing something else leaves them. The rectangle zoom goes
  the same way; the test that pins the opposite is turned round.
- The dialog and the header show the range in effect after the display mode's rule. Inversion turns the limits over;
  removing DC leaves them. One SI prefix for both numbers. OK with untouched text keeps the exact numbers.
- A quantity is the canonical unit with "per second"; its heading is the unit unless it is a voltage or a current. No unit and
  ADC counts are quantities of their own. The function is shared with #534.

**Time axis**
- The main axis counts from the record's start (every reader sets the trigger sample to 0), so "as the main axis" and "the
  record's start" are one choice. «Момент пуску» comes from the time stamps; it is off when they cannot be read or lie
  outside the record.
- An axis may stand among the discrete rows too, and be dragged there. "At the end" is after the last row. (Since #627 the
  discrete rows are dragged too, and all the rows can be mixed.)
- «Створити» opens also for a record with discrete channels only, on this page. A page must not count as the formula editor.
- A right press on the row opens its menu over the whole width and moves no visor. The menu also has «Приховати»; «Канали» lists
  the axis with its visibility box.
- The place of a visor's zero is saved. Labels at the edges move inside the plot or are left out. Rename by a small dialog.
  No comment, level line or horizontal visor on the row. -A / -D / -C and the channel commands leave axes alone.
- `ChanKey` gets a fourth variant with an id that lasts, not an index. The places that would take an axis for a channel
  without a compile error are listed in the unit's brief.

### Units

| Unit | Issue | After |
|---|---|---|
| limits | #533 | spike-band, undo-paste |
| select | #534 | limits (it brings the quantity function) |
| time-axis | #357 | limits |
| vector-window: the shared parts, the page's painters apart, the vector diagram | #530, #482 | — |
| frequency-window | #531 | vector-window |
| plane-panel: the characteristics' panel and the pane's growth | #532 | vector-window |
| plane-view: the plane, its scale, its footer | #532 | vector-window |

vector-window also splits `pane_window`, `diag_cmd` and `toolbar_buttons` by diagram type, so the last three can run at once.

## Without the values: the list of names (2026-12-30, [#586](https://github.com/dmytrobsp/fastview-rea/issues/586))

Chosen by the maintainer from drawn variants after the first test build; it replaces "with «Значення» off the tables keep the
names" above. Layouts: `values-off-vector.svg`, `values-off-vector-20.svg` (10 currents and 10 voltages in seven sizes),
`values-off-circle.svg`, `values-off-differential.svg` in this design's folder.

- «Значення» off (the circle: "none"): no table in any placement; the diagram takes its room. The characteristics stay.
- «Назви» on: no list. «Назви» off: a framed list, white, the frame of a button, 12 from the edges of the vector diagram, 10 from
  those of a plane: the channel's line as in the table (dashed for a current, an arrow on the vector diagram) and its name in bold.
  Currents first, then voltages, with a small gap between them.
- «I макс» over «U макс» in a frame of the same kind in the vector diagram's upper right corner, only the scale that has channels;
  the planes' «Клітинка» with its square in one at its present place. With the values on the scales stay in the tables' headers.
- **The vector diagram's list finds its arrangement**: every number of rows from three up (a group's three phases stay in one column), the
  groups one under the other or side by side, in the upper left or the lower left corner, never over the scales' frame. Taken is
  the one that leaves the largest circle, which may move off the middle; at equal size fewer columns and the upper corner win. When the
  best circle's radius is under a third of the free height or 84 points, the list shows fewer rows, with a slider and the wheel.
- **A plane's list** stands inside the plane, at most a third of its height, more names go into further columns: the circle's in the upper
  left corner, the differential's in the lower right one above the axis; when it would hide a curve there, in the first corner that
  hides none (then the upper right, the upper left, the lower left). It does not jump while a visor is dragged: the corner is chosen
  anew when the channels, the view or the size change.
- The list takes no click from the diagram under it but the wheel and the slider when it has one; a name's tooltip is the table's.
- The printed page and the copied picture keep their legend as it is.

