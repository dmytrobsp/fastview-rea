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

Drawing: [the time by Ctrl + the right button](2027-01-01-marks-menus-ribbon/zoom-time.svg). Described by the maintainer on 2027-01-02, after the lanes' rectangle zoom was dropped (2027-01-01).

- **Ctrl held, the right button pressed in the plot and dragged sideways** selects a stretch of time, either way: a light blue band with two edges over all lanes, stronger on the lane where the button was pressed. No arrows, no duration.
- **Released**, the stretch fills the whole width of the plot, in all channels; heights and visors stay as they are. Any scale can come out of it, not only today's powers of two; Ctrl + wheel goes on from there, and it is saved as the scale is today.
- Nothing more: no way back by a click, no Esc (the maintainer). A press without a drag does nothing, and with Ctrl the right button no longer places В2 **(C)**. A closest limit, so that a few samples always stay in view **(C)**.
- The diagrams' zoom by a right drag is not meant.
- As built **(C)**: the closest view is four steps, five samples; a shorter stretch stands in its middle. Less than 4 pixels is a press without a drag. Ctrl + Shift + the right button still places ГВ2. A step of the history, a dialog, another record in front or the record closed ends the
  drag without a zoom. Another window in front and a second press of the right button end it too. Ctrl + wheel, and the ribbon's two buttons, go about the first shown visor that is in view; where the shown ones are all out of it, about the middle of the view; with none shown, about its left edge. Ctrl + wheel goes back by halves to the whole record; over 25 px a sample it does not go on. `View/XScale` holds the scale with all its digits; 0.11 reads them, but not a scale over 1 (more than 25 px a sample), and opens such a record at its opening scale.

## 9. Everything in view on the planes (#699)

Drawing: [the button, before and after](2027-01-01-marks-menus-ribbon/fit-locus.png). The maintainer, 2027-01-02.

- **A button** under the circle and the differential diagram, the first one, before «−» and «+»: the whole locus and, when they are shown, the whole characteristics come into the visible plane, with a small margin. It makes the plane smaller as well as larger.
- What is drawn counts: with «Між візирами» the part between the visors. Points where the impedance is not defined do not count **(C)**, or one of them would shrink the locus to a dot.

## Constraints

- Behaviour not named here stays. Everything through `lang/uk.ftl` and `lang/en.ftl`. Right at 100–200 % display scale and 50–300 % of the channel area, on Linux and macOS too.
- A `.set` of 0.10 and 0.11 opens as it looked; one of 0.12 opens in 0.11 without loss of what 0.11 knows.
- The functions share parts (the continuation outline, the small panel, number fields with limits): built once, in `menus`, and used by the others.

## Verification

UNIT: each rule above, with the `.set` round trips and undo; a model test for marks (place, move, undo, save). Headless pictures at 100 and 150 % beside the drawings. VM: a clone run of the whole at the end of part 2; the title bar's folded ribbon (drag, snap, maximise) in a clone of its own.

## Open

Nothing.

## Answers for the builder

A builder read the design against the code on 2027-01-01. **Where an answer differs from the text above, the answer holds.** The maintainer's own answers of the same day first:

1. **A mark and the mode of its channel.** A mark remembers the mode its channel was shown in when it was set (instantaneous, RMS, a harmonic with its settings). In another mode it is hidden, until the channel comes back to that one («мітка просто ховається до того моменту поки
   канал не вернеться в той стан за якого мітка була встановлена»). This holds for every mark that stands on the curve or shows a value: time marks, level lines, vertical intervals, texts with an arrow. An interval that shows only time, and a plain text, stay **(C)**. Hidden so, a mark is not among
   those «Показати приховані мітки» brings back. Primary / secondary, inversion and DC removal change the numbers, not the mode: the mark stays and follows.
2. **A difference has no sign**, values and time alike.
3. **A level above or below the curve** is accepted, and the lane's range is widened so that the line is seen; not when the user has given the lane limits: then the line is drawn where it lies, or not at all **(C)**.
4. **-A, -D, -C** stand in the first row of «Значення» in the small ribbon.
5. **«Канали»** can be resized and has only ✕.
6. **0.11 does not show the new marks**; everything else in the `.set` opens there as before.
7. **A double click on the title bar** maximises, folded or not. The ribbon is folded by the arrow, Ctrl+F1, and a double click on the full ribbon's own free room.

The controller: every other proposal of the reading below is taken as it stands. The band «Різниця між візирами» goes on showing time marks that are not hidden.

### Contradictions, most costly first

1. **Marks are outside the undo history.** Design: "Every change is an undo step". Code: comments are deliberately not in any step (app.rs:2037-2042, 2107); place, move, delete, lock, text push none (lanes.rs:2129-2180, 3319-3325). Two more things follow:
   - a live preview written into `doc.comments` marks the record modified even after Cancel: the watch only ever sets the flag (setfile.rs:1929).
   - Answer: a step of its own, `UndoStep::Marks` (3.1); preview and placing live in an app slot, never in the document; one step at OK, at Enter, at the release of a drag. An undo's modified flag comes from the watch by itself.
2. **The `.set` against the Constraints.** `write_comments` clears and rewrites `Moments`, `Areas`, `Levels` (recset.rs:347-350), other children of `Comments` stay. So a new child `Comments/Marks` survives a save by 0.11, but "saved in the new form" takes the old three from 0.11's sight (question 1 above).
   - Also "a `.set` of 0.10 and 0.11 opens as it looked" cannot hold for old elements: red, 3 px, tint. Answer: the constraint says "but for marks".
   - Answer for the form: `Comments/Marks/<n>` (2.1); old lists written empty, except for a kept element whose channel is missing (`CommentKind::Kept`), which goes back in its old form. Elements 0.11 adds are read beside `Marks`.
3. **A rename unbinds a level or an area today, on purpose** (chandlg.rs:506-509, lanes.rs:2957, test lanes.rs:6773). Design: a mark is bound to a channel, and renaming becomes a double click anywhere (#633): marks would vanish from the lanes. Answer: marks keep their `ChanKey` through a rename; the two `comment_rec` / `comment_of` round trips go; the test and chandlg.rs:1798-1809 are turned round.
4. **Renaming a computed channel is refused** (`can_rename`, chandlg.rs:455-460). "Formulas follow, as with the others" needs: alias or definition name (`Computed::key`, `push_key_alias`), `formulas_follow`, the quick analysis pages and loose rows (unit `names`, #601, #603). The inline edit knows only an analog index (`rename_edit: (usize, String)`, lanes.rs:2189; `name_rects` only analog rows, and one per row, lanes.rs:510-513), so the other channels of a combined lane have no rectangle to double-click. Answer: alias, as for a file channel; `rename_edit` by `ChanKey`; `row()` gives back a rectangle per member.
5. **Marks are allowed only for a `.cfg`** (app.rs:1797-1805). The design is silent; in a `.cff` buttons 30-32 would stay grey, though its settings are saved too. Answer (C): allowed for every record; the function goes.
6. **Hover is the selection today** (`comment_hot`, lanes.rs:2808-2827); the design wants a click. It also prints selected (printout.rs:492-493). Answer: `mark_sel: Option<MarkId>`, hover changes only the cursor; print passes none. Press order in the plot: handles of the selected mark, then visors, then other marks, a pasted lane, the rest as now. Without that order a mark just placed by В1 cannot be grabbed at its point: the visor lies on it and wins (lanes.rs:2410-2414). A press beside all marks deselects and places В1 as today.
7. **"Italic" for words in Inter: there is no Inter Italic in the program** (main.rs:760-780; assets/fonts has Regular and SemiBold). К in a mark would do nothing for words. Answer: add Inter Italic and SemiBold Italic (about 420 KB each, same licence; fonts README), also to the printed page's and the PDF's font set.
8. **Harmonics: `ValueMode` is a plain enum of three** used as a hash key, in `.set` bits, in the clipboard, in limits and as `kind` 0-2 of a range (app.rs:290-302, limits.rs:31-37, setfile.rs:246, clipdata.rs:90). Percent breaks one rule of each: the unit is not the channel's, primary / ADC factors do not apply, a range in A means nothing in %. Answer: `ValueMode::Harmonic(Harm { n, periods, norm })`; range `kind` 3 = percent, with factor 1; a range of the other sort is kept but not used while percent, or absolute, is shown. 0.11 drops `kind` 3 (setfile.rs:246) and shows H1: fine.
9. **The ruler's step is in samples, the design's in time.** `ruler_ticks` and `grid_xs` know only two x's (oscgeom.rs:428-449), used by the screen, band, print and added axes. Four traps:
   - In a record with several rates the x axis is even in samples, not in time: one step has several widths. Answer: ticks stand at the x of their moment (a fraction between samples), the step is chosen by the narrowest part in view.
   - Labels are whole ms, seconds have three decimals (oscgeom.rs:500-509): at 0.2 or 0.5 ms they would repeat. Answer: decimals from the step.
   - Samples are numbered from 1 (oscgeom.rs:506): round numbers then stand on sample index 99, 199, and the left edge has no label. Answer: so.
   - Long labels («1 000 000 мкс») are wider than 70. Answer: the distance is max(70, widest label + 10).
10. **The title bar's height** is the system's, 31 at 100 % (ribbon.rs:44-77), and side strips, caption buttons, the DWM margin and snap layouts read it (views/dock_ui.rs:916, 1186, 1271, 1295; winframe.rs:40-50). Folded it is 36. Answer: one `caption_h()` that knows the fold; off Windows or with the system's title bar (`title_row()` false) the folded ribbon is a 36 px row under that bar, without logo and window buttons.
11. **A double click on the free room** folds the ribbon (design) and maximises the window (ribbon.rs:488). Answer: in the title bar it maximises, folded or not; it folds only on the full ribbon's own free room. Folded, one unfolds by the arrow or Ctrl+F1.
12. **In the 640 px drawing nothing is left to drag the window by.** Answer: the logo is a drag handle and at least 24 px stay free before the arrow.
13. **"Buttons above do not close the menu"**, but the two colours open a modal dialog (lanes.rs, `MenuCmd::Color`). Answer: these two close it.
14. **The rectangle zoom goes**, but its result is the display limits: both write the same range (`ChanView::window`, `Computed::window`). The gesture can go, the range must stay. What is left behind: 2.8.
15. **Keys.** `popmenu::show` eats Enter, Esc, arrows, Home, End and takes typed letters as mnemonics before its rows are drawn (popmenu.rs:766-782): a text field in a menu gets nothing. The lanes' menu has a second machine of its own (`MenuKeys`, lanes.rs:3336-3352, 3120-3165). Answer: 3.2, one machine, a focused field first.
16. **Alt = free.** A mark's end is a sample number, so free of peaks and edges, never between samples; the design's "stand on samples … Alt = free" should say so. On some Linux desktops Alt + drag moves the window: note it in KNOWN-LIMITS.
17. **Ctrl+Tab** is refused by a comment (app.rs:3139-3142), and a test fixes the key table at seven keys (app.rs:4206): change both.
18. **«Повернути до початкового стану»** already does height and limits in one step (chansel.rs:400-404): only the name and the removal of the two limits' items are work.
19. **Submenus.** Only lanes.rs has any: the diagrams, «Назва», the axis' zero; `popmenu` has none. So "every context menu" is: channel, time scale, added axis. The «Файл» menu is not one. Good news for U2. Since 2027-01-02 every menu of the program takes the new look (#722, the maintainer).
20. **Wording.** The window's list of controls lacks what the drawing has for a level line: «Пунктир», «На всю довжину каналу», «Прозорість» (45 % in the drawing, "half" in the text: take 50). The drawing's added axis has «Одиниці ›» as a submenu, today five rows (lanes.rs:3635): take the drawing. The ends on a discrete channel stand on its change (snap-discrete.svg, #643), not in the text of §1.

### Gaps

#### 2.1 Marks

| Question | Proposed answer (C) |
|---|---|
| `.set` form | `Comments/Marks/<n>`: `Kind`, `Channel`, `ChannelTo`, `From`, `To`, `Value`, `Line` (place in the lane, 0-1), `Side`, `TextX`, `TextY`, `View`, `Frame`, `Arrow`, `Full`, `Dashed`, `Opacity`, `LineColor`, `Locked`, `Visible`, and the text as `Run<i>` children (text or field, format). Unknown or damaged attribute = default; an unknown `Kind` is kept and written back |
| Load settings from a file | As today: comments are read only at opening (setfile.rs:1115), marks too |
| Undo of other steps | A merge moves marks by `MarkId` (places.rs); delete, settings load and record restore drop and return them (setfile.rs:720-770, app.rs:3754-3769, setfile/delete.rs). All match on `CommentKind`: 23 files name it or the list |
| Old moment without a text, old level, old area | A live field is put in: time; level; duration. A text stays in front of it |
| Old moment's channel | The first visible analog lane, else the first visible row |
| Old area's lanes not neighbours | The model takes any two channels; "neighbours" is a rule of the button only. Lanes reordered later: the mark goes across what is between |
| Old "text hidden" (`visible = 0`) | The whole mark hidden |
| A channel hidden, or deleted | Not drawn while hidden; deleted with it, back with the undo |
| Combined lane | One lane = one channel: the first in `group_paint_order`; both ends may be in one lane |
| More than two rows selected, or the same lane twice | Interval off when more than two; with one row both ends on it. Time mark, text: the topmost selected. Axis rows between two lanes do not count |
| Pasted, not merged lane | No marks (other time grid); a selected one turns the buttons off |
| Time mark on a discrete channel | Shows the time; the value columns in the window are absent |
| Vertical interval | Off when an end is discrete or the quantities differ |
| Text too high for a 24 px discrete row (#636) | It may stand over the row above, on its white ground |
| A missing sample under a mark (#587) | «—» |
| Number format in a field | As the header shows it (`Shown`, prefix), 4 digits; time in the main scale's unit, decimals by the sample step |
| Both visors missing | ⅜ and ⅝ of the view; one missing: the middle |
| While placing | A click moves В1 as always. Esc, another tool, another tab, undo, save and close cancel. Arrows, Enter and Esc need the view's focus (lanes.rs:2712), so the button gives it back to the view |
| «Текст … open for typing» | Its window opens with the word selected |
| ГВ1 stands on another lane, kind changed to level | ГВ1 counts only on the mark's lane; else the field «рівень» takes the value at the mark's point and the focus: that is "the program asks" |
| Level line behind the curve, in print too | A pass of its own between `paint_ground` and `paint_lanes`, and at the same place in printout.rs |
| Delete on a fixed mark | Deletes |
| Ctrl+C with a mark selected | Copies channels as today; marks are not copied |

#### 2.2 Snapping

- A click that places a visor snaps too. The change stands on the first sample of the new state. Hidden and pasted discrete channels: no.
- The horizontal visor takes computed lanes as today (`hviz_at`), not pasted ones; on a combined lane the peaks of every curve, the value in the lane's scale.
- Peaks of a large record: per pixel column min / max, not per sample.
- «Прив'язка візирів» is kept in the program's settings (`View/BindVisors`), not in the record.

#### 2.3 Menus

- «Видалити», «Дублювати» and the marks' item act as now on the selection; «Перейменувати…» only with one channel selected, for a combined lane the first.
- Hide all / show hidden: all marks of the record; absent without marks.
- Delete: only with the view's focus, no text field, no dialog, no menu; in an outside diagram window nothing.
- Keys in the button rows: ↑ ↓ between rows, ← → in a row, → on a «›» opens, ← comes back, Space or Enter presses.
- A copy of a diagram (№2 …) has its own state (`copy_flag_state`): "on all / some / none" counts over №1 and the copies.

#### 2.4 Harmonics

- Limits for several channels: the smallest of each. N ≤ half the channel's **own** rate / `lf`; periods as `FreqLimits` (diagram_ui.rs:299). `lf` = 0: off.
- N = 0: the magnitude, as the frequency diagram (signal.rs:83-90). In percent with H1 or RMS 0: «—» (#622). Impedance channels with known angles have only N = 1 (app.rs:1735-1739): N fixed at 1 for them.
- The panel's presses are no undo steps, like the other modes. Combined lanes take the mode as a whole; combining sets «Миттєві» as today.
- Keys `Harmonic` = «n p norm» in the channel's section, beside the old bit; clipboard: a new attribute beside `show_flags`. 0.11 shows H1.
- Ctrl+Shift+A takes it as a value already (selkeys.rs asks only "not instantaneous"). The badge replaces today's chip «1» (lanes.rs:1277, 1335).

#### 2.5 Time scale

- Own step keeps number and unit; another unit of the axis converts it, samples ↔ time sets «Автоматично»; absolute time takes seconds.
- Absolute time below one second: 1, 2, 5 × 10ⁿ ms.
- «Як в основної осі» takes the mode and the length, not the lines: the lines start at the axis' own zero.
- Small ticks: five parts for 1 and 5, four for 2.
- Keys `View/RulerStep`; `Step` in an axis' node (a save by 0.11 drops this one, setfile.rs:257-262).
- No undo step for the main scale (unit and grid have none), one for an added axis, as its unit.
- The step for the print comes from the printed page's own scale.

#### 2.6 Sections

- The list also holds **rows that are no channels**: differential pairs, R/X pairs, time axes (chandlg.rs:119-142), some with boxes. Cards «Пари» and «Осі часу» at the end, fixed, only when there are any.
- «Впорядкувати за списком» needs an order inside a section, so a drag within one moves the channel, and the order is saved. Combined lanes stay together at their first channel; hidden rows take their place too; axes stay below the row above them.
- Form: `View/Sections` (not a root section: channels are root sections by name, a channel «Sections» would collide), channels by their name in the file, computed ones by definition name. Sections are in `settings_read`, `DocSnapshot`, `SettingsSnapshot` and the watch.
- Undo: adding, renaming, moving, deleting a section are one step each (C); folding and the search are no changes and not saved with the record.
- A click on a name renames today (chandlg.rs:1357-1361): it must become "select", and the double click renames.
- A new channel whose kind has no section, or a pasted or merged one: «Без розділу». Duplicates stand beside their original.
- A section's box uses the cell's rules (`cell`, `set_cell`): only where it applies; hiding dissolves combined lanes as today.
- The search opens folded cards while there is a text in it.

#### 2.7 Ribbon and tabs

- Several tab groups, folded: the list holds the records of all groups, in tab order. Without tabs a record cannot be dragged into a second group: unfold first.
- Ctrl+Tab: in tab order over all groups, round at the end; also from an outside diagram window.
- The front tab of a group that is not active: a grey outline and semibold.
- The dot: `needs_save_prompt`'s flag, for inactive records too.
- Print preview: always its own full ribbon, whatever the fold. F10 + F: anchored to the folded «Файл».
- A group's button is blue when any of its own is on; in the narrow form «Значення» shows the mode («RMS»).
- The scale field: whole numbers; `change_area_scale` and the start-up refuse all but six values today (app.rs:2565, 2598). 0.11 reads 110 as 100.

#### 2.8 What the lanes' rectangle zoom leaves behind

**In the `.set`: nothing of its own.** It sets the channel's range and that is saved as `DisplayLimits` (setfile.rs:230-247), the key the limits' window writes; a file does not say which of the two made it. So a lane zoomed in 0.11 opens in 0.12 in that range, as limits: «Lim.» shows and changes them, «Повернути до початкового стану» takes them away. No migration, and the key must not be dropped.

**Undo**: a zoom is a lane step like any change of limits (lanes.rs:2157-2161); the history is not saved. Nothing to keep.

**Goes with the gesture:**
- `RectZoom` (app.rs:701), `drags.rect_zoom` (app/groups.rs:129, 174, 198), `Command::RectZoom` (app.rs:2308, 3022) and its state (lanecmd.rs:496), the reset at a change of scale (app.rs:2587) and in `CommentMode` (app.rs:3037);
- in lanes.rs: `Act::RectZoom`, `Act::WindowZoom`, the press (2450), the rubber line (2473-2490), the cursor (2795), `analog_at` (1690, no other caller), the menu row (3466), and the condition "no rectangle zoom" in the grips, the channel drag, the lost record and the hover (604, 2340, 2382, 2621, 2812);
- `Doc::apply_window_zoom` (chansel.rs:409) and `window_from_fractions` (oscgeom.rs:380), used by nothing else outside tests;
- `cmenu-rect-zoom` in both languages; README line 17.

**Stays:** `Window`, `set_shown_window`, `reset_zoom_selected`, the clip of a lane in limits (lanes.rs, `OscView::row`), `Command::ResetZoom`. The diagrams' zoom by a right drag is other code and shares none of this.

**Tests**: those of the gesture go (lanes.rs:7248, 10035; the arming in lanecmd.rs:1077 and lanes.rs:7541). Those that only need a lane with a range, or some drag under way, get another one: limits.rs:361, 561, 685, 786 and window_tests/dumps.rs:466 `set_shown_window`; lanes.rs:5345, 8269, ribbon.rs:1132, window_tests/record_tabs.rs:367 and tab_groups.rs:688 a limit or a visor drag.

Until the new zoom is described and built, a part of a lane's values is enlarged only by numbers, through «Lim.». The new zoom will want the plot's press and drag, so it collides with U9 and U11 in lanes/input: best known before U11 starts.

### Shared parts, built first

**3.1 Marks' model** (`comments.rs` → `marks/model.rs`, no egui)

```rust
struct Mark { id: MarkId, kind: MarkKind, text: Rich, look: Look, place: Place, locked: bool, hidden: bool }
enum MarkKind { Interval { a: End, b: End, vertical: bool }, Time { at: End }, Level { chan: ChanKey, value: f64, span: Option<(usize, usize)> }, Text { at: End, frame: bool, arrow: Option<usize> }, Kept(..) }
struct End { chan: ChanKey, k: usize }
enum Piece { Text(String, Fmt), Live(Field, Fmt) }          // Rich = Vec<Piece>
enum Field { Shown, Time(Which), Instant(Which), Rms(Which), Harm(Which, usize), Level }   // Which = Diff | Start | End
impl Mark { fn chans_mut(&mut self) -> impl Iterator<Item = &mut ChanKey>; fn samples_mut(&mut self) -> impl Iterator<Item = &mut usize>; }
impl Doc { fn field_text(&self, m: &Mark, f: Field) -> String; }
impl App { fn mark_step(&mut self, serial: u64, change: impl FnOnce(&mut Vec<Mark>)); }   // UndoStep::Marks(Vec<Mark>): the whole list, swapped
```

`chans_mut` and `samples_mut` replace the matches in places.rs, setfile.rs, delete.rs, own_set.rs, new_record.rs, merge_ui.rs: with them a fifth kind costs nothing.

**3.2 Panels and menus** (`widgets/panel.rs`, used by popmenu, lanes, ribbon)

```rust
fn joined(menu: Rect, sub: Rect, at: Side) -> (Shape, Vec<Shape>);      // one outline, the thin line between
fn place_sub(menu: Rect, row_y: f32, size: Vec2, bounds: Rect) -> (Rect, Side);
struct Keys { /* hot row, hot cell, in the sub, field has the focus */ }  // replaces MenuKeys
enum PanelRow<C> { Item{..}, Buttons(Vec<Cell<C>>), Radio{..}, Field(Num<C>), Sep }
enum Picked<C> { Keep(C), Close(C) }                                     // "does not close the menu"
```

**3.3 Number field**: widgets/numfield.rs takes whole numbers from 1 (`usize`, `max`). Needed: a least value (0 for a harmonic, 50 for the scale), decimals, a unit at the right, empty for "differ". Extend it, do not write a second one.

**3.4 Peaks and edges** (`snap.rs`, no egui): `nearest_peak(cols: &[(f32, f32)], at: Pos2, min_px) -> Option<Peak>`, `nearest_change(on, range, k, px) -> Option<usize>`. Visors and the marks' ends use both.

**3.5 The scale** (`ruler.rs`, no egui): `fn ticks(s: &Scale, view: &TimeView) -> Vec<Tick>` with `Tick { x, len, label: Option<String> }`; ruler, grid, band, added axes and print read this one list.

### What takes longer than it looks

1. **The text with live fields (U12).** egui's TextEdit has one plain string, its cursor counts that string's characters, its undo keeps strings only. Whole fields that Backspace removes at once, formats on a part, the caret never inside a field, copy and paste, Ctrl+Z: expect an own `TextBuffer` with spans, or an own editor. The riskiest piece; begin early, with a trial first.
2. **Marks through the history (U4).** Merge, deletion, settings load, Save As and own_set each treat comments in their own way; 0.11.0 found faults just there. Random chains from the first round.
3. **Harmonic over time (U8).** Each sample sums a whole window (signal.rs:40-60, 103-118; freqcorr.rs:183-197). A million samples, 400 a period, 10 periods: 4·10⁹ products per channel and per press of an arrow in the panel, and `run_definition_batch` runs the formulas too. It needs a running sum (started anew at intervals, against drift) or work in the background; with the measured frequency the window changes its length and the running sum does not fit: that path may need a progress or a limit.
4. **One outline over two areas (U2).** The submenu's size is known a pass later; fractional scales, menus cut to the screen and scrolling (`scrolled`), left side, top and bottom edges. The maintainer accepts the flush form: set a limit of effort and take it.
5. **The title bar (U17).** Snap layouts, top resize band (5 px over buttons that begin at 4), side strips, 100-200 %, maximised; only a clone shows it.
6. **Time marks' layout (U7).** Text left or right, no room at the plot's edge, an interval narrower than its arrows, two lanes of different height, several marks on one spot (nothing says they avoid each other: they do not).
7. **Tests pinned to today's look**: ruler_ticks, grid and band tests, flat_look.rs (tab colours), the key table, `comment_mode` tests in lanes.rs, scale tests over `AREA_SCALES`. Count them into U3, U5, U11, U16.
8. **Two languages in fixed slots.** Each new ribbon and menu text is in the slot registry (ribbon_items.rs, last tests) and must fit at every scale in uk and en.
