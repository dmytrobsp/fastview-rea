# Marks, snapping visors, menus, harmonics, the time scale, sections, a small ribbon

Milestone 0.12.0, part 2. Issues: [#642](https://github.com/dmytrobsp/fastview-rea/issues/642)–[#647](https://github.com/dmytrobsp/fastview-rea/issues/647),
[#349](https://github.com/dmytrobsp/fastview-rea/issues/349)–[#353](https://github.com/dmytrobsp/fastview-rea/issues/353), [#358](https://github.com/dmytrobsp/fastview-rea/issues/358),
[#633](https://github.com/dmytrobsp/fastview-rea/issues/633), [#636](https://github.com/dmytrobsp/fastview-rea/issues/636).

Status: every look and behaviour below was described or approved by the maintainer on 2026-12-30 and 12-31, drawing by drawing. What the controller decided alone is marked **(C)**; most of it was told to the
maintainer and not objected to. The drawings, in [the folder beside](2027-01-01-marks-menus-ribbon/), hold for look and sizes at 100 %; the text holds where they differ. Names and numbers in them are made up.

## 1. Marks (#352, #353)

Drawings: [on the lanes](2027-01-01-marks-menus-ribbon/marks-on-lanes.svg), [placing](2027-01-01-marks-menus-ribbon/marks-placing.svg), [the interval's window, variant A](2027-01-01-marks-menus-ribbon/marks-window-interval.svg),
[the other windows](2027-01-01-marks-menus-ribbon/marks-windows-others.svg).

The maintainer drew marks like dimensions on a technical drawing: thin black lines, filled arrowheads, numbers in Roboto Mono, words in Inter, a light white ground under the text.

### The four kinds

| Kind | Placed by | Shows at first | Bound to |
|---|---|---|---|
| **Interval** (button 30) | visors В1 and В2 | the time between them | two points: a channel and a moment each |
| **Time mark** (31) | visor В1 | the channel's value there, in the mode the channel is shown in | a channel and a moment |
| **Level line** (a kind of the time mark, chosen in its window) | horizontal visor ГВ1; without it the program asks for the value | the level | a channel and a value |
| **Text** (32) | visor В1 | the word «Текст», open for typing **(C)** | a channel and a place on it |

- **The channel**: the selected one; without a selection the lane under ГВ1 / the first visible analog one **(C)**.
- **Interval between two channels**: two neighbouring lanes selected: В1's end goes to the upper, В2's to the lower one. An analog and a discrete lane too. Not neighbours: the button's tip says so and it is off **(C)**.
- **Horizontal or vertical**: a vertical interval shows the difference of the two values; the two points stay the same when the view changes.
- **Too narrow for its text**: both arrows from outside, the line going on between the ends, the text over the left arrow's line.
- **Several rows**: the text grows upwards from the line; a time mark's line is as long as its longest row; its rows are aligned to the vertical line, the side its arrow points to.
- **Level line**: dashed and half transparent at first, always behind the curve; over the whole lane, or a piece of it with handles at both ends and in the middle; its text is moved freely along it.
- **Text**: plain, framed, with an arrow to a point of the curve, or both; moved freely on its lane. A plain one has no time or value to set.
- **Zoom**: font and line widths never change with the zoom of the time axis, only lengths do. They scale with the display and the channel area as everything there.

### Placing

With the needed visors shown a button places the mark at once. Else the missing visor appears in the middle of the visible view, the mark is drawn at half strength and follows while the visor is moved by the mouse or the arrows; **Enter** sets it, **Esc**
takes back the mark and a visor that came with it. After Enter such a visor goes as well **(C)**.

### Handling

- A click selects a mark (blue, with handles), a drag of a handle moves that end, a drag of the line moves the whole mark up and down in its lane(s); dragging the text over to the other side turns the arrow **(C)**. Ends stand on samples; near a peak on the peak; Alt = free **(C)**.
- A double click opens its window. Delete deletes it. Every change is an undo step.
- Right click: «Параметри…», «Закріпити мітку» (a tick; a fixed mark is not moved by the mouse), «Приховати мітку», «Видалити мітку». The lane menu has one place for «Приховати всі мітки» or, when any is hidden, «Показати приховані мітки».
- The window's fields set the position by number: time for an interval's ends and a time mark, the value for a level line, the arrow's time for a text with an arrow.

### The window (variant A)

One window, all at once: format bar (bold, italic, underline, size, text colour, line colour), the text, «Вставити в текст», the kind or view, the position, OK / Cancel. Changes show on the lanes while it is open; Cancel takes them back.

- **Inserted values are live**: a blue field in the text, put where the caret stands, removed whole by Backspace, that follows the mark when it is moved.
- Interval: a table of difference, start, end × time, instantaneous, RMS, harmonic N; each button shows the value it puts in. Between two channels the value difference is off when their quantities differ. Time mark and text: one row of the same. Level line: the level.
- The format acts on the selected part of the text, without a selection on all of it.
- No grey notes under fields; a row that does not apply is not there.

### Old elements

Moments, level lines and areas of an older `.set` open as the new kinds: a moment as a time mark with its text, a level line as a level line, an area as an interval over its first and last lane, its text kept **(C)**. They are saved in the new form; 0.11 must still
open the file (it may not show the new marks) **(C)**. The area's tint goes; #636 with it. The record's own comment (`.hdr`) is not touched.

Printed as shown, hidden ones not.

## 2. Snapping (#643, #351)

Drawings: [discrete](2027-01-01-marks-menus-ribbon/snap-discrete.svg), [peaks](2027-01-01-marks-menus-ribbon/snap-peaks.svg).

- **Vertical visors**: while a discrete channel is selected, a visor moved by the mouse jumps to that channel's change (either way) within 8 pixels at 100 %, of those in the present view; a small ring shows it. With several discrete channels selected: all of them **(C)**.
- **Horizontal visors**: with «Прив'язка візирів» pressed (a switch, remembered **(C)**) a moved ГВ stands on the nearest peak, a maximum or a minimum, of the analog lane under the pointer, in the visible stretch of time at the present zoom; nearest to the pointer in x and y. Ripples under 3 pixels are no peaks;
  without a peak in view the highest or lowest visible value. It passes freely to other analog lanes. The ring stands on the peak.
- **Alt** held: no snapping. The arrow keys never snap.

## 3. Menus (#644, #350, #633)

Drawings: [the channel's menu](2027-01-01-marks-menus-ribbon/channel-menu.svg), [several diagrams](2027-01-01-marks-menus-ribbon/channel-menu-diagrams.svg).

- **Buttons above** (they do not close the menu): values «Миттєві», RMS, «DFT ›», -DC, −1, АЦП; diagrams «Частотна», «Векторна», «Кругова»; name Ж К П, its colour, the curve's colour. Pressed = all selected channels have it.
- **Diagrams with several of a type open**: the button gets «›» and opens their list with ticks and «На всіх» / «На жодній»; filled = on all, underlined = on some, plain = on none.
- **Actions below**: «Перейменувати…», «Сумістити канали» or «Роз'єднати канали», «Дублювати», «Копіювати» Ctrl+C, «Вставити» Ctrl+V; the marks' item; «Повернути до початкового стану» (height and limits); «Приховати», «Видалити» Delete. With several selected the number stands beside duplicate and delete.
- What does not apply is not shown. A discrete channel: name and colours, −1, rename, duplicate, copy, paste, marks, hide, delete.
- **Delete** on the oscillogram deletes the selected mark, else the selected channels, with today's question about dependants.
- **Rename**: a double click on any channel's name, and the menu's item; computed channels too, here and in «Канали»: formulas follow, as with the others.
- The limits' two items and «Лінія рівня» leave; «Прямокутне збільшення» goes altogether (the maintainer, 2027-01-01): a new zoom takes its place, section 8.
- **Lim.** (button 23) opens «Границі відображення» for the selected channels; off without one.
- **Every submenu of every context menu** is a continuation of its menu: one outline, the submenu's top at its row or the menu's top, a thin line between, no overlap, on the left where the right has no room. If the joined outline cannot be made clean at some edge: flush, with a straight common border.

## 4. Harmonics (#349)

Drawing: [the panel](2027-01-01-marks-menus-ribbon/channel-menu.svg).

A small panel under the ribbon's DFT button and, the same one, beside the channel menu's: harmonic N with its frequency, periods, «Абсолютні» / «% від H1» / «% від RMS» as in the frequency diagram. It acts at once on the selected analog channels; no OK. A click outside or Esc closes it. Fields are empty where the selected channels
differ. The lane then shows the harmonic's RMS value over time (the RMS mode's window of P periods), the badge H3 and, in percent, %; unit and range accordingly. «Перша гармоніка» of today is N = 1, P = 1, absolute; a `.set` with it opens so and, while it is just that, is saved in the old form **(C)**.
0 = the DC part. N up to half the sampling rate. «Миттєві» or RMS leave the mode. Limits, statistics, marks, copies, printing and Ctrl+Shift+A take it as a value, as they take H1 today.

## 5. The time scale (#645)

Drawing: [today and round](2027-01-01-marks-menus-ribbon/time-scale.svg).

- **Automatic**: the smallest step of 1, 2, 5 × 10ⁿ of the unit whose labels stand at least 70 pixels apart at 100 % and do not touch; 4 or 5 small ticks between; labels at multiples of the step from the axis' zero, whatever the scroll; the grid on the labels. Absolute time: round clock times (1, 2, 5, 10, 15, 30 s, 1, 2, 5 … min). Samples: round numbers.
- **By periods**: 1, 2, 5, 10 … periods of `lf`, labels «1 Т», «2 Т»; lines exactly at the periods from the zero; off without a frequency. The closest zoom: parts of a period as ticks, no labels for them **(C)**.
- **Own**: a number in the axis' unit; where its labels are too tight every 2nd, 5th, 10th stays.
- In the scale's context menu: «Крок шкали» with the three, its present choice in grey at the right. An added axis: «Як в основної осі» (default) and the three, in its menu and on its page in «Створити» **(C)**. Saved in the `.set`, printed as shown. The zoom stays as it is.

## 6. Sections of channels (#642)

Drawing: [the window](2027-01-01-marks-menus-ribbon/channels-window.svg).

- Cards for sections, subsections inside, both fold by a chevron; dividers; a number of channels beside each name. A section's box: all on, all off, a dash for some; it switches all its channels.
- «Розділ», «Підрозділ», a search by name, «Форматування» as today. Channels are dragged between sections (several at once) or moved by «Перенести в розділ…»; sections themselves are dragged **(C)**; renamed by a double click; deleting one leaves its channels in «Без розділу».
- **A record without sections**: one section per kind of signal present: currents, voltages, impedances, powers, others, discrete. Automatic ones are not saved until the user changes something **(C)**. New computed channels go into the section of their kind, while there is one **(C)**.
- «Впорядкувати за списком»: the lanes take the list's order, one undo step; sections alone never move a lane. Saved in the `.set`; 0.11 opens such a file.

## 7. The small ribbon and the tabs (#647), the scale list (#646)

Drawings: [ribbon and tabs](2027-01-01-marks-menus-ribbon/ribbon-and-tabs.png), [narrow](2027-01-01-marks-menus-ribbon/ribbon-narrow.png), [the scale open](2027-01-01-marks-menus-ribbon/ribbon-scale-open.png),
[the scale list](2027-01-01-marks-menus-ribbon/area-scale-list.svg).

- **Fold**: an arrow at the ribbon's lower right, Ctrl+F1, a double click on its free room; remembered. Folded, everything stands in the title bar, 36 high: «Файл», save, undo, redo, «Діаграми», «Канали», «Значення», «Візири», «Мітки», «100%», «Створити» (with copy, paste and synchronisation in its list), «РЗА» (no list; off until it exists), the record's name
  with the list of open records, the arrow back. Groups open their buttons as a small panel with names of the rows. Primary / secondary and Kст are in «Значення» **(C)**. The free room still drags the window.
- **Narrow**: first the labels go, then the buttons scroll by the wheel over them and by ‹ ›; the record's name, the arrow and the window's buttons stay.
- **Tabs** (ribbon open): 28 high, no strip above; the active one in a full blue outline with a light fill and a semibold name; dividers between the others; a dot before the name of a record with unsaved changes; the coloured stripe goes. The list of the folded ribbon in the same style, with a cross per record. Tab groups side by side keep their tabs when the
  ribbon is folded and there is more than one group **(C)**.
- **Ctrl+Tab / Ctrl+Shift+Tab**: the next / previous record.
- **The scale list**: as narrow as its button, the chosen value outlined; the last row is a field for a value of one's own, 50–300 %, Enter; outside the limits a red border and a tip, nothing changes. In the folded ribbon the four zoom buttons stand above it and do not close it. Line widths stay whole pixels.

## 8. The zoom (#358)

The maintainer, 2027-01-01: «прямокутне збільшення прибирай я розкажу як хочу зробити зум». The rectangle zoom of the lanes goes with the new menu; what comes instead is theirs to describe. The diagrams' zoom by a right drag is not meant **(C)**.

## Constraints

- Behaviour not named here stays. Everything through `lang/uk.ftl` and `lang/en.ftl`. Right at 100–200 % display scale and 50–300 % of the channel area, on Linux and macOS too.
- A `.set` of 0.10 and 0.11 opens as it looked; one of 0.12 opens in 0.11 without loss of what 0.11 knows.
- The functions share parts (the continuation outline, the small panel, number fields with limits): built once, in `menus`, and used by the others.

## Verification

UNIT: each rule above, with the `.set` round trips and undo; a model test for marks (place, move, undo, save). Headless pictures at 100 and 150 % beside the drawings. VM: a clone run of the whole at the end of part 2; the title bar's folded ribbon (drag, snap, maximise) in a clone of its own.

## Open

1. **The zoom** (section 8): waits for the maintainer's description.
