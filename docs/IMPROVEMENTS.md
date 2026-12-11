# Deliberate differences from the original

CASTOR reproduces the original's behaviour; where it behaves
differently on purpose — an improvement — the difference is listed here.
Each entry says what the original does (addresses in the original's executable /
`mfc120u.dll` as references), what ours does, and why, with the issue or
pull request it came from. Differences we know of and don't fix are a
separate list: [ACCEPTED-DIFFERENCES.md](ACCEPTED-DIFFERENCES.md). A difference listed in neither
is a bug.

Ours improves on the original only where the original visibly fails or
misbehaves and the better behaviour is obvious (the maintainer,
2026-10-30). The pull request that makes an improvement adds its entry.

## Extras

- **«Дополнительно (CASTOR)»** in the application menu: our own
  commands (demo record, CSV / PNG export, `.fvb` loading). The original has
  no such submenu. Reason: tools for the reconstruction and for users, kept
  apart from the original's menu so its items stay where they are.
  Since 0.8.0 the submenu is named «Додатково» / "More" (from the language files) and also holds the language
  template command (#348).
- **The program's own name, CASTOR (#344).** The original shows its maker's name and logo, its site and contacts, in
  its window title, «О программе», the splash screen, the status bar's last pane and the printed page (a logo in the
  header, a footer naming the maker with its site). Ours shows only its own name, CASTOR (COMTRADE Analysis &
  Synthesis Tool for Oscillogram Records): the title «CASTOR - <document>», the splash and «О программе» with the
  name and the words it stands for, an empty slot where the header's logo was, no last status-bar pane, the footer «Отчет сформирован
  программой CASTOR». The executable is `castor` / `castor.exe`, with its own Windows version strings. The clipboard
  format is registered as «CASTOR Clipboard Data», so copied channels pass between instances of ours, not between
  ours and the original. The settings live in a `castor` folder beside the old `fastview-rea` one; while the new
  folder has no settings file the old one is read (once; the next save writes the new file and the old one is left
  alone). The bundled library's block names lost the device-line prefix («<line> - <block>» became «<block>»), so a
  record's `.set` saved by ours names its block in a way the original does not know; a `.set` from the original or
  from ours up to 0.7.3 still finds its block (the one named by the saved name's part after its first « - ») with its
  уставки, and is rewritten with the new name at its next block save. Reason: the maintainer's decision (#344): the
  project no longer carries the original's maker or name.

## The CASTOR layout and look (milestone 0.8.0, #92, #348, #155, #354)

The maintainer drew the main window anew and chose one flat light style, Inter and Roboto Mono, Ukrainian and English
from language files, and a graph that follows the display scaling (2026-12-04 / 12-10). The design:
[2026-12-09-castor-layout.md](design/2026-12-09-castor-layout.md), [2026-12-10-display-scaling.md](design/2026-12-10-display-scaling.md).
The original's pixel-parity tests of what these replace were rewritten or deleted; the behaviour tests stay.

- **The main window as the maintainer drew it (#92).** The original's window is MFC's: the system title bar, an
  Office-2007 ribbon of tabs («Главная», the rest) with the orb, a quick-access toolbar beside it, a tab row with the «?»
  button, the oscillogram's tabs, a six-pane status bar. Ours has, top to bottom: its own title bar (the program icon,
  «CASTOR», flat minimise / maximise / close; the free area drags the window; `FV_SYSTEM_TITLEBAR` keeps the system's),
  a ribbon of one row with no tabs and five groups (the file button, «Діаграми», «Вигляд осцилограми», «Редагування»,
  «Аналіз РЗА»), the record tabs, the channel area and the status bar. The orb became the «Файл» button (the same
  application menu), the quick-access toolbar is gone (undo, redo and save are small buttons of the first group), the
  ribbon's minimising and its menu are gone with the tab row. The ribbon's buttons are the layout's numbered items:
  the diagram panes, «Канали», one toggle each for hiding the analog (-A), discrete (-D) and unchanging (-C) channels,
  a primary / secondary slider, «Kст», the value modes, the statistics rows, -DC and -1, the visors, the marks, the
  vertical and horizontal zoom, the scale (item 35), «Створити» (the quick analysis), copy and paste. In a narrow window
  the big buttons become icon-only, then the groups collapse into drop-downs, right to left, and the last group's strip
  scrolls. Tooltips are flat (a title and a sentence). Keytips remain for the file menu and the print preview only
  (F10). Functions that do not exist yet have a button drawn at 40 % that ignores clicks, its tooltip «З'явиться в
  наступних версіях» (the DFT window #349, the visible range #350, binding the horizontal visors #351, the text mark
  #352, the interval and time marks as the maintainer will describe them #353, synchronisation #355, the
  relay-protection analysis #356). Reason: the maintainer's drawing; the original's Office look and its extra chrome
  are not wanted.
- **One flat light style; the nine «Стиль» looks, the orb, the quick-access toolbar and the tab row are removed
  (#92, #91).** The original lets the user choose among nine looks («Стиль»: Windows 2000, XP, Office XP, 2003, VS 2005
  and four Office 2007 colours) and draws every control in the chosen one. Ours has one look and no choice: white
  backgrounds, a pale 1 pt outline on every button and the slider at rest, rounded corners (6), hover and pressed fills,
  a checked button with a pale blue fill and a 1 pt blue outline (its icon and text keep their colours), blue focus
  and selection, menus, dialogs, panes, scroll bars and tooltips in the same tokens; no dark theme (#91 was closed on
  the maintainer's decision). The «Стиль» menu, the skin setting and the persisted look are gone (an old settings
  file's key is ignored). Reason: the maintainer wants one simple modern look.
- **Inter and Roboto Mono instead of Tahoma (#92).** The original draws text in Tahoma and Segoe UI (the system's
  fonts). Ours bundles Inter (Regular, SemiBold) for the interface and Roboto Mono (Regular, Italic) for the channel
  values, the ruler and the status bar's values, with DejaVu Sans as the fallback for symbols; the same faces are used
  on screen and in the print (PDF and Direct2D). Reason: the fonts of the maintainer's drawing; they are free to ship
  (OFL 1.1) where the original's are not, and they are the same on every platform.
- **The interface in Ukrainian and English, from language files, with user languages (#348).** The original is in
  Russian only. Ours has every interface text in a Fluent file (`uk.ftl`, `en.ftl`, English the fallback for a missing
  key); the language is chosen in the settings («Мова / Language», the OS language by default: Ukrainian gives `uk`,
  anything else `en`) and applies at once. A user adds a language, or overrides single keys of a shipped one, with a
  `<code>.ftl` file in `languages/` of the settings folder (or beside the executable); a template with every key, its
  English text and a comment naming the place and the room it has is written on first run and by a command of the
  application menu's «Додатково» / "More" page («Створити шаблон мови…» / "Create a language template…"). A text that does not fit its slot is shrunk to 85 %, then cut with «…» and shown in full in the
  tooltip, so the layout does not break; a test lays out every shipped text at every display step. Units are shown in
  the language (кВ, А, Гц, мс / kV, A, Hz, ms). What a record or a file says (channel, station and device names, the
  `.set` and `.fvb` contents, the unit parser's spellings) is never translated, and a saved file never depends on the
  interface language; text we generate and write (a generated channel name, the merged record's header, a CSV's heading,
  the printed header and footer) is written in the language at the moment of writing. The bundled demo record and
  characteristic library come in two versions, and the program opens the one of the language. Russian interface text
  is gone (an old `.set` or `.fvb` keeps working). Reason: the maintainer's decision (2026-12-04, 12-09): Ukrainian
  and English, editable files, languages added from a template.
- **The channel header, the discrete rows, the ruler and the status bar of the layout (#92, #373).** Analog channel
  header: the name in black (the original frames it in the channel's colour), then the value at the first vertical
  visor with its unit in Roboto Mono, and a line for each statistics row shown; -DC, -1 and RMS are **markers** at the
  header's right edge, shown only while that function is on for the channel (outlined, no fill; a click turns that
  function off for the channel, a group's marker shows while any member has it and clears every member), where the
  original shows always-present glyph boxes; small grey chips mark the states that have no button (window zoom, ratios
  applied, first-harmonic mode, ADC counts). The panel is as wide as its content needs and never under 274 (100 %),
  and a longer name is cut with «…» (the tooltip has it). A discrete row is a solid bar in the name's colour where the
  signal is 1 (a selected row's bar in the accent colour), its height 47 at 100 %, scaled with the display. The time
  ruler sits right under the last lane (pinned to the bottom when the lanes fill the view). The status bar has a field
  for each visor that is shown («Верт. візор N», «Г. візор N» with their values) and one interval field per kind while
  two are shown, instead of the original's six fixed panes. The record tabs are a tab per open record (the name cut with
  «…», the tooltip with the full name); tabs shrink to a minimum, then the rest sit behind a list. Printing uses the
  same header and rows, the markers printed as plain labels while on. Reason: the maintainer's drawing and his answers
  of 2026-12-09 / 12-10.
- **-A / -D / -C, a height per lane, a colour for the name and the curve (#92).** The original has «Скрыть /
  Показать дискретные» and «Дискретные без изменений» (discrete channels only), one global lane height, and a curve
  colour that also colours the name. Ours: **-A** and **-D** hide and show the analog and the discrete channels
  (computed channels and groups count as analog; pressed again they show exactly what they hid), **-C** hides every
  channel whose displayed samples never change over the record, analog ones too (all-NaN counts as unchanging; a group
  only if all its members are); vertical zoom (buttons 33 / 36 and Alt+wheel) acts on the **selected lanes** only, each
  getting a height factor kept in the `.set` and used by the print, and on the global height when none is selected;
  the channel's context menu gains «Колір назви…» and «Колір графіка…» (the name's colour, default black, kept in the
  `.set`; the curve's colour as before), «Прямокутне збільшення» and «Лінія рівня», and keeps «Перша гармоніка» and the
  reset to the original size (which also clears the selected lanes' factors). Reason: the maintainer's layout and
  answers (2026-12-09).
- **The graph and the diagrams follow the display scaling, and the channel area has its own scale (#155, #354).** The
  original draws the oscillogram and the diagrams in device pixels at any scaling, so at 150–200 % the channel text and
  lines are too small to read (the ribbon and the rest scale). Ours scales on screen, in whole pixels, with the display
  (one point per device pixel stays): the channel area's text, markers, rows, tables, legends, hit tolerances and lane
  heights; the curves, the grid and the visor lines (a pen of 1 / 2 / 2 / 2 / 2 px at 100 / 150 / 165 / 175 / 200 %,
  widening the crisp runs the 1 px line was made of); the diagram panes' text, strokes and tables; the docking chrome and
  the merge bar's lengths (hairlines stay 1 px). Ribbon item 35 is a drop-down of the **channel-area scale** (75 / 100 /
  125 / 150 / 175 / 200 %, on top of the display scaling, kept in the settings, not in the `.set`); it grows only the
  furniture, not the time scale (pixels per sample stay; the ruler keeps its tick pitch and thins its labels), and
  changing it keeps the top lane in place. Lanes are therefore taller at scales above 100 % (their heights are kept in
  100 % units, so a lane height raised earlier to compensate can be lowered again). Printing is unchanged by the scale
  (the channel pages are made at 100 % whatever the screen shows; the diagram pages still follow the system dpi, #370),
  and a copied picture is what the screen shows. Reason: at 150–200 % the original's channel text and lines are too
  small to read (the maintainer, #155, #354).

## Records (COMTRADE, #8)

- **A UTF-8 `.cfg`.** The original widens every `.cfg` token through the
  program's `Display Encoding` (`0x422300`, default 1251) and knows no BOM:
  a C37.111-2013 export in UTF-8 shows mojibake, the BOM as «п»ї» before
  the station, unless the whole program is switched to UTF-8 (VM). Ours
  reads a `.cfg` / `.cff` that starts with the UTF-8 BOM, or is of revision
  2013 and valid UTF-8 with multi-byte Latin / Greek / Cyrillic text, as
  UTF-8 whatever the setting, the BOM stripped. Reason: the standard
  prescribes UTF-8 for 2013; the original visibly fails on it.
- **A U+FFFD in a name** (an exporter that cut a name mid-character). The
  original shows «?» (the ANSI narrowing of `0x422300`, under UTF-8 too);
  ours keeps the character. Reason: it is what the file says — lossless,
  saved back byte for byte, and it marks the cut.
- **A `.hdr` beside a UTF-8 `.cfg`.** Ours reads it as UTF-8 too when it is
  valid UTF-8, whatever the program encoding (otherwise it guesses as before). The original reads the `.hdr` in the program
  encoding or guesses 866 / 1251, so under 1251 a UTF-8 export's comment
  (32805) is mojibake there. Reason: the comment of a UTF-8 record is
  UTF-8 text, as its names are.
- **Saving a record read as UTF-8.** The original never reads a record as
  UTF-8 by itself. Ours writes such a record — while its names go out in
  UTF-8 — all in UTF-8 (the `.cff` sections and markers too), with a BOM
  when it had one or when it would not read back as UTF-8 without.
  Reason: the saved file reads back as it was, with no 1251 / UTF-8 mix.
- **«Кодировка» on a record read in UTF-8 / KOI8-R.** The original offers
  OEM / ANSI only (`doc+0x6e8`, `0x44a112`, `0x44a330` → `0x4543e0`); its
  names exist only as ANSI strings — narrowed with Windows' best fit, «?»
  where 1251 has none («√ ─ ä ∆» show «v - a ?», VM) — so that is all the
  way back from 866 gives. Ours gives the same two entries the same
  results — ANSI those narrowed names, OEM their bytes read as 866 — and
  lists the record's own encoding as a
  third entry, current at open (a stored `Codepage` other than 0 selects
  it), which gives the names back as read, nothing narrowed or
  best-fitted («√», box-drawing, U+FFFD kept). Reason: the combo shows the
  record's real encoding, and coming back from 866 / 1251 loses nothing of
  the record's own names, which come back as read. A stored `Codepage`
  other than 0 / 1 on such a record is not kept raw (the third entry is
  current for it); on a 1251 / 866 record the original's rule applies (ANSI,
  written back).
- **A name pasted or merged into a record that cannot hold its letters is
  kept as typed (#81, the maintainer's decision 2026-10-31).** The original
  keeps a pasted or merged name as the bytes of the record's code page only.
  Ours keeps the name as an alias, shown as typed across every «Кодировка»
  switch, when its text does not come back from those bytes:
  - *Record read in KOI8-R* (no і ї є ґ; the original has no KOI8-R record
    mode, ours before kept such a name as KOI8-R bytes, so the letters came
    back as «?» after a switch away and back): ours keeps the name as typed.
    A name KOI8-R holds stays a plain stored name, re-decoded like the
    record's own, except while 866 is shown: there the names are the OEM
    view of the bytes, which KOI8-R cannot give back, so every Cyrillic name
    pasted under 866 is kept as typed.
  - *Record read in 1251 / 866, shown in the other one at the paste*: the
    original keeps the name as the shown code page's bytes, so back in the
    first it reads as those bytes (every pasted name is garbled, «(вст.)»
    becomes «(ўбв.)», L9.404, clone). Ours does the same for a name the
    shown code page can hold; a name it cannot hold (і under 866) is kept as
    typed instead of turning into «?».
  - *Record read in 1251 / 866, shown in its own code page*: a name with
    letters that page lacks (copied from a UTF-8 / KOI8-R record: «√», «ä»,
    і under 866) is kept as typed. The original cannot hold those letters
    at all: it has no UTF-8 view, its copy of such a name is already
    best-fitted («a», «v»), and only і under 866 would show «?».
  - *Record read in UTF-8*: the bytes hold every letter, so a name is an
    alias only while 866 is shown and the name has a letter 866 cannot hold
    (і); otherwise it follows «Кодировка» as the record's own names do (1251
    its ANSI narrowing, 866 its OEM view).
  Reason: a name that cannot survive its own bytes is lost for good in the
  original; keeping it as typed costs nothing.
- **ADC codes beyond ±2³¹** (float32-range samples with a tiny `a`). The
  original truncates the code to a 32-bit int (`0x422250` → `0x411bf0`),
  every such code −2147483648; ours keeps it whole. Reason: the true raw
  sample; ours' ASCII `.dat` writer already writes such codes whole,
  where the original's saved file holds −2147483648 throughout. A binary
  `.dat` or a `.cff` (always binary) stores 32-bit ints: there such codes
  are lost in ours as in the original — ours saturates to the nearest
  bound (±2147483647 / −2147483648), the original writes −2147483648.
- **A batch after a formula channel's alias (#256).** The original's batch (`0x415780`) finds a definition's channel
  by the channel's shown name (`0x42e810` / `0x42e940` -> `0x42edf0` -> `0x401bd0`, `+0x68`). After a `.set` gives a
  formula channel an AliasName, the definition's name (`+0x64`) matches no shown name, so every later batch (a full
  recompute, a flag command, «Рассчитать», the quick analysis) inserts a duplicate channel under the definition's name
  and leaves the aliased channel frozen with its old values. Ours matches the definition to its channel by the
  definition's name and updates the aliased channel in place, adding nothing; later formulas that name the definition
  or the alias both resolve. For the same reason an aliased channel's definition name also counts as taken for
  generated formula names and in the formula editor's name check, where the original compares shown names only
  (`0x48bed0`, `0x486a50`) and can end with two definitions of one name; ours gives «X_2». Reason: a duplicate
  channel on a flag click and a frozen channel are visible failures; the user's decision of 2026-11-30.

- **ASCII times past 2³¹ µs (#212).** The original's ASCII loader converts a row's rounded µs time to 32 bits
  (`0x4518b7` via `0x411bf0`): in a record longer than about 35.8 minutes every later row's time saturates at the
  limit. Ours keeps the full value. Reason: a time axis stuck at one value is a visible failure; the decision of the
  2026-11-27 triage.
- **The time axis of a record whose steps disagree with its rate (#234).** On a malformed record whose time column
  disagrees with its sampling rate (a synthetic 5-row record on a clone) the original labels every tick of the time
  axis 0; ours labels the ticks by its rule (0 / 3 / 7 / 10 ms there). Normal records' axes are the same. Reason: a
  row of zeros says nothing; the decision of the 2026-11-27 triage.
- **A start time without «:» (#43).** The absolute-time labels and the date / time bands read the record's start
  time token by `_wtoi` of the hours and minutes and `_wtof` of the seconds (`0x464350`, `0x4222d0`); on a token
  without a «:» the original takes the later fields from uninitialised stack, so the labels depend on whatever the
  stack held. Ours counts a missing field as 0, so a time
  «12» is 12:00:00. Reason: a label built from uninitialised memory is undefined; a stable, defined reading
  beats it (the record: L9.18).

## Behaviour

- **Channels that share a name (#58).** The original finds a channel's
  group by its name (`0x455b30` compares names exactly, and so do the
  group lookups in its 20 callers, ledger L9.395): in a record with two
  channels of the same exact name, or a digital channel named like an
  analog group member, the namesake is taken into the group — its lane
  paints the group's members instead of its own samples, and hiding or
  flagging it acts on them. Ours keeps groups per channel, so each lane
  shows its own channel. Reason: a lane that shows another channel's data
  is wrong whatever the record; only records with duplicate names (which
  COMTRADE discourages but allows) are affected. The maintainer,
  2026-10-30.

- **A level or area whose channel name no longer resolves.** The original
  blanks its whole oscillogram view (VM run, ledger L9.227); ours leaves
  that one element out. Reason: the blank view is a paint failure, not a
  feature.

- **Names after «Кодировка» (#7).** The original re-decodes every channel
  name in place (`0x4543e0` → `0x425960`) and keeps every name-keyed
  reference as text: a formula on the old names then fails («Имя канала
  задано неправильно.», the whole quick-analysis batch with it; VM), the
  levels and areas stop drawing (ledger L9.227) and the quick-analysis
  pages forget their picks. Ours rewrites what named a channel to its new
  name — the formula channels' references (digital channels' included),
  the differential / R-X pairs, the quick-analysis pages' stored picks and the vector diagram's angle reference — and
  keeps the levels and areas on their channel. A name that stands for two
  channels on either side (866 reads «В» and «С» alike, as «T») is not
  followed: that reference fails as in the original instead of reading the
  wrong channel. Reason: the channel is the same, only its decoding
  changed; the user's work on it should not break.
- **Display scaling on a monitor other than the primary one, and after a
  live scale change (#5, #6).** The original is system-DPI aware (its
  manifest's `dpiAware`): its dpi is fixed at sign-in to the primary
  monitor's, and it paints in device pixels at that dpi. On a monitor at
  another scale, or after the scale is changed without signing out,
  Windows bitmap-stretches its window by the ratio of the two scales —
  blurry, and larger or smaller than 1:1. Ours is per-monitor DPI aware
  and keeps one point per device pixel on whichever monitor its window is
  (from the window's first frame, and again each time its monitor's scale
  changes): crisp and 1:1 there, so smaller than the original's stretched
  picture on a 150 % monitor beside a 100 % primary, larger the other way;
  on a scale change Windows resizes the window while its content stays
  1:1. On the primary monitor at the sign-in scale both are the same
  (device pixels; see `device_zoom` in `crates/fastview-gui/src/main.rs`).
  MFC's chrome — ribbon, captions, tab strips, status bar, menus,
  tooltips, dialogs — is laid out for the system dpi in both (#12): there
  ours shows it unstretched like the rest, at its system-dpi size (the
  ribbon of a 100 % sign-in stays 100 %-sized on a 150 % monitor, where
  the original's is stretched to 1.5 ×; `crates/fastview-gui/src/dpi.rs`). Since 0.8.0 the channel area and the diagram
  panes follow the display scale too (see «The graph and the diagrams follow the display scaling», below).
  Reason: the stretched picture is the blur #5 / #6 report.
- **The lanes' names after «Кодировка» (#7).** The original's lanes keep
  the old names until their next layout (a missing repaint, ledger
  L9.350); ours shows the new names at once. Reason: a stale repaint.
- **The fundamental's own label in «% of the fundamental» (#60).** The
  original prints the label as `(v · 100) / v`, with the bar's value and
  the norm both taken from the same spectrum call (the label at
  `0x4704e7`–`0x4704f3`, the format by `0x46f5a0`). In doubles that is
  exactly 100, or 100 plus an ulp (printed «100»), or 100 minus an ulp,
  which its "%2.1f below 100" branch prints as «100.0» — wider, so it can
  also rotate differently. Ours always prints «100» for the fundamental's own
  bar (the bar at the number of periods, when the norm is the fundamental,
  not the RMS); the other bars are computed as the original does. Reason:
  the fundamental is 100 % of itself by definition; «100.0» is a rounding
  accident of the format's branch, not a choice.
- **The caption drag of a docked pane shows the move cursor (#90).** The
  original floats a docked pane once the pointer is more than the system
  drag distance (SM_CXDRAG / SM_CYDRAG, read once at start-up,
  `0x1005a5fb`) from the press along an axis, wherever the pointer is
  (`0x10086f3a`; clone at 100 %: 4 px stays docked, 5 px floats the pane
  with the pointer still on it), and keeps the arrow cursor: the four-way
  move cursor in its docking code (`0x100d66dd`, `0x100d75a8`) is set only in the
  immediate, non-smart docking mode, which the original does not use; the
  clone showed the arrow at 0 / 3 / 4 / 5 px and, with the button held,
  at 8 px (a reading under mouse capture, so the binary is the firmer
  evidence). Ours floats at the same distance and shows the four-way move
  cursor from the press on the caption (not on its pin or close buttons)
  and while the pane is dragged, for a docked or a floating pane (an
  auto-hidden pane's caption does nothing, so keeps the arrow); the left
  button only. Reason: the maintainer's request (2026-10-30): the arrow
  gave no hint that dragging on would pull the pane out of its dock.
  The distance: ours grows it with the display scale (5 px at 125 %, 6 at
  150 %), by the maintainer's decision; the original reads the system
  metric once at start-up, and whether Windows scales that metric at a
  scaled display was not checked, so this may be parity. (An earlier build
  of ours also asked the pointer to leave the pane: a fix to match the
  original, not an improvement.)
- **A slid-out side or top pane starts below the caption row (#110).** The
  original lays a slid-out auto-hidden pane over the window's whole height
  (a side pane) or width (a top one) from the window's top, its caption
  under the window's caption glass (L9.410); a pin or
  close pressed there still acts (clone, a left pane: the pin docks it
  back, the close hides it, the ribbon button then unchecked), but the
  buttons are invisible, and on a right or top pane they lie under the
  window's own buttons, so they can't be reached at all. Ours starts the
  pane below the caption row, so its caption shows and its pin and close
  work on every edge; the pane is that much shorter. Reason: the
  maintainer's decision (2026-10-31): a pane's pin and close should be in
  reach. The hide check still covers the band above the pane up to the
  window's top, as the original's pane does, so the pointer resting
  between a top strip and its pane keeps it out. A strip button under the glass (a left strip's first stub) is
  hovered as in the original, which is parity, not an improvement.
- **A pane's tab dragged out of its strip shows the move cursor (#111).**
  The original keeps the arrow while a tab is pressed and pulled out of
  the strip (`0x100690b4`, `0x10068657`; clone, 100 %: the arrow before
  and after the tab leaves the strip). Ours shows the four-way move
  cursor from the press on a tab of a strip with several tabs (left
  button) and while it is dragged, as for a caption drag (the entry
  above). The distance is the caption's, grown with the display scale.
  Reason: as for the caption, it hints that dragging on pulls the pane out.
- **A channel drag dropped on another record's view or diagram does nothing (#74).** With two tab groups, the original
  runs the drop on the *active* document (`0x4415b0`; the lane is found in the drop window): channels dragged out of
  record A and let go on record B's view: the lane under the pointer in B's view is added, by its number, to A's
  selection without repainting A; then the combine runs on B's own current selection, which joins or is refused with message 1086 (clone). The drag carries only channel
  numbers (the private format, `0x42be30`), no record identity, so the result is arbitrary. Ours remembers the record
  the drag began in and treats a drop on another record's view as a drop outside: no change, no message, and the
  "no-drop" cursor over that view (the drag keeps auto-scrolling it, as the original's drop target does). A diagram
  pane shows the active record only, so a drag begun in a record that is no longer the active one drops nowhere
  there either. Reason: the maintainer's decision (2026-10-31); Copy / Paste remains the way to move channels
  between records.
- **The frequency diagram's «%» labels of a constant channel read 0 (#93).** A channel stuck at one non-zero value
  has no harmonics and no fundamental, but computed in floating point each bin holds rounding noise (around 1e-14 of
  the level). In «% of the fundamental» mode the original divides that noise by the noise (`0x4704e7`) and prints
  meaningless percentages and a huge DC figure (in absolute mode the harmonics print 0, the DC bar the level).
  Ours prints «0» on every bar when the fundamental is below 1e-9 of the window's largest |sample|; the threshold sits five orders above
  the noise and three below a ripple of 1e-6 of the level, so real signals, near-constant ones included, keep their
  labels. Reason: the maintainer's decision (2026-10-31). The «% of RMS» mode is untouched (its norm is the level).
- **A BINARY or binary32 record of three rows numbered 1, 2, 3 or fewer opens (#171).** The original checks the record
  size by reading the first three sample numbers (and the fourth after 1, 2, 3) unconditionally (`0x451be0` for BINARY,
  `0x4521bd` for binary32); with too few records the read is a null read and the program dies with an access
  violation (exception 0xc0000005 on a clone, fault offsets at `0x451c9c`–`0x451cd1` and `0x452198`–`0x4521d9`; no
  window, no message; synthetic records of 1, 2 and 3 rows numbered 1, 2, 3 in both formats, all six crash; four
  rows and more load; other numberings take BINARY's fallback size or binary32's error 330, in both programs). Ours
  loads such a record at the computed record size. Reason: a crash in the original is a visible failure; the
  controller's ruling (2026-11-01).
- **A `.cff` saved after a lane paste is consistent (#192).** With a pasted lane in the record the original's `.cff`
  counts the written channels in its CFG part (`3A`, `2D` on the clone record) but its DAT part (BINARY, int32)
  carries a column for the lane in front of the file channels (a clone run: 26-byte rows where 22 are declared).
  Such a file cannot be read back correctly — inferred for a record labelled BINARY; an ASCII-labelled one reopens
  as garbage in both programs. Ours writes the DAT part of the channels the CFG part declares. Reason: the
  original's file is internally inconsistent; the controller's ruling (2026-11-01).
- **Quick analysis on crafted input: a record without samples with a formula, and page 539 with two stored reduction methods (#193).**
  (1) The original's `.osc` reader (`0x4524b0`; we no longer read `.osc`, #59) has no zero-sample check (only the `.cfg` / `.cff` loader has one,
  `0x450bc1`), so a header-only `.osc` loads with no samples; ours has no such record from a file, but a record built in
  memory can be one. A formula over it runs the batch (`0x415780`) with zero
  samples: the evaluator never runs, and the unit walk (`0x415bd0`) reads the token at the position an earlier
  evaluation left (only the per-sample evaluate resets it, `0x419997`; the tokenizer does not). The token getter
  (`0x419800`) is bounds-checked: a position past the formula's tokens throws string 343 «Синтаксическая ошибка в
  формуле», an in-range bracket token becomes the unit. So the result depends on the definition evaluated before it
  in the session: a spurious syntax-error box or a wrong unit (the manager's initial position was not read).
  Ours always walks the formula from its start: empty channels with the formula's own unit, no spurious error.
  (2) A `.set` that stores two 539 reduction methods makes the formulas outnumber the names list (one set per arm);
  `0x4167f0` pairs them by index with no bounds check (`0x416c61`-`0x416c9d`) and reads past the names vector:
  undefined (garbage or a crash). Ours names the extra lines «_2», «_3»... Reason: both are reachable only through a
  hand-made `.osc` / `.set` (in ours, a hand-made `.set`); a defined, error-free result beats a session-dependent fault or undefined behaviour.
- **The horizontal bar's first sample and position on long records (#196).** The original's Shift+wheel
  (`0x45d990`) and the bar's thumb drag (`0x45d6d0`) compute the first sample as (N − V) × position in 32-bit
  arithmetic before dividing, and the bar update (`0x45d4a0`) computes the position from first × 10000 the same way.
  Past about 429 000 samples the products wrap modulo 2³²: just past the limit a wheel notch or a thumb position near
  the end puts the first sample near the record's start (a visible jump), further on somewhere else wrong in the
  record, and the update's wrapped position is a wrong starting point for the next notch. Ours computes in 64 bits.
  Reason: a first sample far from where it belongs on a long record is a visible failure; the controller's ruling
  (2026-11-01).
- **The merge bar's «Канал 1» after «Кодировка» (#48).** With a pending paste, after an encoding switch the
  original's merge bar keeps showing the old name in «Канал 1» while every other place shows the re-decoded one (a
  missing refresh). Ours shows the new name there too. Reason: one name in one place and another elsewhere is a
  visible inconsistency; the decision of the 2026-11-27 triage.
- **The oscillogram's printed page has no black areas (#180).** On some setups (a Windows 11 clone with Microsoft Print
  to PDF, Letter and A4) the original's printed and previewed oscillogram page fills only the upper-left part of the
  margin rectangle and the rest is black — its memory bitmap's unpainted area stretched in (`0x405970`, MM_ISOTROPIC).
  Ours always fits the view to the margin rectangle. The black area starts at the same column with and without the
  vertical scroll bar, at both window sizes tried (1200 × 700 and maximised) and with 6 or 24 lanes (clone, #313). Reason: black areas on paper waste toner and
  hide nothing useful; the decision of the 2026-11-27 triage (the rule behind the black area was not decoded).
- **A визир switched on beyond the end of a short record (#251).** The original's ribbon toggle (`0x45c120`) clamps the
  placed sample only at 0. On a record shorter than three quarters of the plot, В2 / В3 land past the last sample. The
  status bar and the difference band then give times beyond the record's end, while the lines (and their labels) are
  drawn one label-column width left of that position, over samples they do not belong to (clone, one run at the opening
  scale on a 60-sample record; the cause of the offset was not read). Ours limits the placement to the last sample, so
  the line, the band and the status name the same sample. Reason: the original's three readouts of one визир disagree,
  and its line points at no sample it reports; the decision of the 2026-11-27 triage. The same limit holds for a визир
  dragged with the mouse: the original lets a drag leave the record (the status bar reads a time beyond the end, 78 ms on
  a 47 ms record, clone), reads 0 in every lane's value readout and shows the vector diagram's table as 0.0 / 0.0 with no
  vectors; ours stops the drag at the last sample, where the readouts, the table and the vectors are that sample's.
  Reason: a time with no data behind it reads as zeros, and its line is not on a sample (#260, the user's ruling of
  2026-11-30).
- **Infinite samples of a formula lane on paper (#260).** The original's printed page puts a formula lane's infinite
  samples (a formula dividing by zero, e.g. by a channel with zero samples) on the lane's top edge and draws a thin
  line from the lane's first point up to the top of the printed area, through the lanes above — unlike its own screen,
  which puts them on the lowest row (clone, Print to PDF of a record with such a lane; the cause is probably
  out-of-range coordinates reaching the printer's device context, not a rule of the program). Ours prints the paper
  like the screen. Reason: the stray line crosses other lanes; the decision of the user, 2026-11-30.
- **Keys in a popup menu cut to the work area reach every row (#216).** In the original (CMFCPopupMenu, a work area
  smaller than the menu; the ribbon's «Стиль» menu walked on a clone, a context menu not walked by keys) ↓ keeps the highlighted row in view by
  scrolling, but once the list is scrolled the rows above the window are out of the keys' reach: ↑ from the first
  visible row wraps to the last row, ↓ from the last row wraps to the first row still in view without scrolling, Home
  lights the first row in view (not the first of the menu), End goes to the real last row (↓ from the top reaches it too). The rows above can
  then be reached only with the wheel or the arrow band. Ours walks the whole list: ↑ / ↓ / Home / End go to the
  menu's real rows and scroll them into view. Reason: a key that cannot reach the first rows of a menu, and Home that
  does not go to the first row, is a visible failure; the decision of the 2026-11-27 triage (keep ours if the
  original's keys are worse).
- **«Коэффициенты трансформации»: the cells are selected the spreadsheet way (#214).** The original selects cells
  only by a Shift + double-click (a rectangle from the anchor, `0x47b020`); a single click selects nothing, the edit's
  commit (`0x47b3d0`) writes the typed text into every selected cell and then clears the selection unless Ctrl is
  held, and Enter / Esc in the edit are the dialog's OK / Cancel. Ours works as Excel does: a click selects one cell
  (the anchor), press and drag selects the cells the pointer spans (a drag over the name column takes the whole rows'
  value cells), Shift + click extends the rectangle from the anchor, Ctrl + click toggles a cell and Ctrl + drag adds
  a rectangle; a double-click opens the edit (the first click of it does not reset a selection it lands in), and the
  value typed goes into every selected cell whose own text differs from it when the edit commits — Enter, losing the
  focus or a press on no cell commit and keep the selection, a click on another cell commits and resets the selection
  to that cell; Esc cancels the edit and keeps the selection (neither closes the dialog). Dragging a selection past the
  list's view scrolls it. With the list focused the arrows move the selection (Shift extends it), F2 edits the anchor cell
  and a typed digit starts an edit replacing the text; with no edit open Enter and Esc are the dialog's OK and Cancel. The drawing of the selected cells, the `%g` formatting and OK / Cancel
  are the original's; a commit changes only the selected cells whose text differs (the original compares the edited
  cell's text only, so a group whose edited cell already holds the value is left as it is). Reason: the user's request
  (2026-11-27): the familiar spreadsheet way instead of a double-click scheme nobody finds.
- **A sampling rate whose quotient by the network frequency is 0 in «Настройки частотной диаграммы» (#43).** The
  dialog's exchange (`0x46ee70`) bounds the periods by N div (R div trunc f), R the record's sampling rate and f the
  network frequency; for a record whose R div trunc(f) is 0 the original divides by zero. Ours takes that quotient
  as 1, so the periods are bounded by N; the harmonics bound, trunc(R / f · 0.5) · periods, is then 0 and ours refuses
  every harmonics value with MFC's range message, so the dialog can only be cancelled — instead of faulting. Reason:
  a division by zero is no behaviour to keep; the record: L9.133.
- **The window never waits for the loader (#43).** The original opens a record on a worker thread (the per-sample
  recompute `0x428490` and the `.set` apply `0x44f5b0` run there, L9.332) while a modal progress dialog (DIALOG 492,
  timer `0x471870`) is up for a big record; the frame then repaints and the bar moves. The UI thread blocks in the
  worker's infinite wait in two cases: after «Отмена» (until the worker's next cancel poll, or until it ends where
  nothing polls — the `.cff` split, L9.268), and for the whole of a load under the size threshold, which shows no
  dialog (`0x44f1f8`–`0x44f245`, `0x44f311`–`0x44f352`, the worker `0x44f410`; L9.31). Ours never waits: «Отмена»
  drops the load at once and the loader stops at its next poll unseen, and a small record is read on the thread too.
  The counters, the 500 ms bar steps and the cancel rules are the original's. Reason: a window that does not answer
  after a cancel looks like a hang; the difference is small. Ours blocks input to the frame while the progress
  dialog is up, as the original's modal dialog does: DIALOG 492 is drawn by `dialogs::dlg`, so `modal_up` holds and the
  frame takes no pointer or key input (a test pins it). The record: L9.31, L9.268, L9.332, L9.441.
- **Alt+F4 right after a pane's caption ✕ (#43).** Observed on a clone: right after the caption ✕ hid the vector
  diagram's pane, an Alt+F4 did nothing in the original (the window stayed and nothing was saved); on its own Alt+F4
  closes the window. The cause was not read. Ours closes the window every time. Reason: it looks like a focus slip,
  not a designed behaviour; the record: L9.278.
- **The «Каналы» rename with pair rows (#43).** The original's in-place rename stores the list item index the edit
  was opened on (`0x435c31`) and the commit (`0x435c80`) uses it as the index into the record vector
  (`0x435eb2`, `0x435f57`; also the duplicate-name scan's self-skip, `0x435da1`). With a differential or an R/X pair
  row in the list, which has no record of its own, a digital row after them no longer matches its record. Ours acts
  on the record the edited row stands for, whatever pair rows precede it. Reason: renaming the channel that is
  shown is the only sensible result; the record: L9.199.
- **Parallel consecutive lines of a characteristic polygon (#43).** The original takes vertex i of a `<polygon>` as
  the intersection of line i−1 and line i with no check (`0x409860`, fed to GDI by `0x409c00`); for two parallel
  lines the division by zero gives infinity (NaN for coincident ones), which becomes 0x80000000 in device space and
  the GDI call fails (L4; what is painted afterwards was not observed). Ours drops that vertex and fills the rest,
  painting nothing only when fewer than three vertices remain. A scan of the shipped library (62 characteristics,
  97 polygons) finds no such pair at the default parameters; nine characteristics reach it when parameters are set
  to certain values (for example two angle parameters made equal, which makes a slope line and an inverse-slope
  line parallel). Reason: a parameter value or a hand-made `.fvb` that makes two consecutive lines parallel should
  degrade, not fail the figure; the record: L4. Ours also drops a vertex beyond 10^6 units, a guard against a
  runaway near-parallel vertex with no counterpart in the original.
- **The colour pick's helper window (#36, #276).** While the colour dialog picks a colour from the screen, the original
  (mfc120u, the window creation at `0x100760dc`–`0x100760f1`) shows a `WS_POPUP | WS_VISIBLE` helper with
  `WS_EX_TOOLWINDOW | WS_EX_TRANSPARENT` over the desktop window's rectangle (the primary screen), not topmost. Ours is a
  topmost, non-activating popup over the whole virtual screen, so a click on a second monitor during a pick is
  shielded too (a click on the taskbar or a topmost window is taken in both). Reason: a pick's click must never reach another program; the user's decision of
  2026-11-30 (#276).
- **No help UI (#56).** The original's «?» on the tab row is a split button: its face opens the help file
  (its help file), its arrow opens a menu of «Помощь» (enabled, with its image; it opens the same help file) and
  «О программе...»; its tooltip offers the help topics; and «Параметры страницы» has a «Справка» button
  (PSD_SHOWHELP). Ours ships no help file: the «?» button's menu was cut to «О программе...» alone and the tooltip said «О программе»
  (the button itself was then removed, #318, below), and Page Setup has no «Справка» (the other
  controls stay where they were). Reason: no help system will be used, so these entries are dead; the user's
  decision of 2026-12-01.
- **No «?» button; «О программе...» under «Дополнительно» (#318).** The original has the «?» split button in the
  ribbon's top-right corner, right of «Стиль» (its menu: «Помощь», «О программе...»). With no help system (#56) it
  held only the About box. Ours has no such button, tooltip, key tip «A» or menu (the «Стиль» menu went too, in 0.8.0:
  see the CASTOR layout below). «О программе...» is the last row of the application menu's «Дополнительно» page («Файл» →
  «Дополнительно») and opens the same box; by keys F10, «F», «X» («Дополнительно»), «B» (the row) — key tips of ours. Reason: a button
  for one dead-end entry is clutter; the user's decision of 2026-12-01.
- **No parameters bar and no ribbon button that toggles it (#319).** The original has a bar of the record's
  parameters (station, recorder, start and trigger times, duration ...) over the oscillogram, and a ribbon button
  (face «Осциллограмма», tooltip «Параметры осциллограммы») in an unnamed last panel of «Главная» that shows or hides
  it; its visibility is saved with the workspace. Ours has neither: no bar, no button, no panel, no saved key (an old file's key is ignored and dropped); the first thing under the ribbon
  is the oscillogram. The dialog «Параметры файла...», which is itself titled «Параметры осциллограммы» (it holds the
  names' code page), stays. Reason: the user found the bar of no use; the decision of 2026-12-01.
- **The bad-channel-name box once per record, with an offer of the names' encoding (#321).** The original reruns the
  record's definition list (the `.set`'s formulas, the quick analysis's, the rows kept without a channel) after every
  operation that recomputes (invert / DC / ADC, value modes, stats rows, «Коэффициенты», the sample rate, a merge, the
  batch `0x415780`), and each rerun that meets a formula naming a channel the record no longer has (names read in a
  wrong code page do not match the names the formulas were written with) raises «Имя канала задано неправильно.»
  (error 0x162, posted at `0x475680`) again, so such a record shows the box after every operation. Ours shows it once
  per record (the first time, also when the open raises it); the later reruns stay silent, other failures keep their
  boxes. Right after its OK a small dialog «Кодировка названий каналов» lists the code pages (866 MS-DOS,
  Windows-1251, UTF-8, KOI8-R), each with how the record's first four non-ASCII channel names read in it, the
  current one chosen: OK applies the chosen one exactly as «Кодировка» does (names re-decoded, references renamed,
  #7) and runs the definition list again over the new names, Отмена leaves the record. No offer when every channel
  name is ASCII or all code pages read them alike (the encoding is not the cause). The file parameters' «Кодировка»
  combo shows UTF-8 / KOI8-R as an extra entry when the offer put the record there. The `.set` keeps UTF-8 / KOI8-R too
  (#325): next to `Oscillogram/Codepage` (0 / 1, written as before, 1 for these two) a key `CodepageEnc` of ours says
  `utf-8` or `koi8-r`, written only when the record's code page is one of them and differs from the encoding the record
  was read in; our reader lets it win over the number when the number is not 0 (a 0 is a later 866 choice by a version
  that does not know the key), an unknown value falls back to the number, and a file without it loads as before. 1251
  chosen on a record read in UTF-8 / KOI8-R stays as before (stored 1, read back as the record's own encoding). A code
  page switch (the file parameters' combo, the offer's OK) marks the record modified, so the choice is not lost without
  a save. The original reads the number by its name (0 = OEM, anything else ANSI, `0x4543e0`, `0x44f808`) and does not
  ask for our key, so by the code we have it opens such a `.set` in 1251 as it does today. Limit: after the first box a
  failing formula of a quick analysis adds nothing and says nothing more. Reason: a box that repeats after every
  operation blocks the work and tells the user nothing new; the user's decision of 2026-12-01.
- **No ОМП (fault location) (#324).** The original has a ribbon tab «ОМП» with a panel of two buttons: «Параметры»
  opens the dialog «Параметры ОМП» (the line's stations, sections and channels, in a tree and a property grid, with
  the settings loaded from and saved to `.omp` files) and «Анализ» runs the single- or double-ended location, shows
  its result in a bar under the ribbon (with «Сохранить...» for a `.txt` report) and adds the channel «Lкз» and the
  flags «КЗ фазы А / B / C» to the record. Ours has none of it: no tab (the ribbon has no tabs), no
  buttons, no dialog, no result bar, no result channels; the engine and the `.omp` files are gone too. A `.set` that
  carries the settings (its `WrongPlaceFinding` section) opens with no box and no change; ours does not read the
  section and keeps it as it was read when the `.set` is saved again (the `.set` saved for an ordinary record no longer has the
  default section the original always writes). Reason: the user does not use the feature; the
  decision of 2026-12-02.
- **Windows: the system page setup, with our page in its sample (#263).** The original's «Параметры страницы» is MFC's
  `CPageSetupDialog` (`0x448a90`): comdlg32's page setup with the printer button and the paper choice greyed (paper
  selection disabled), margins and orientation editable, its sample showing two stock bitmaps. Our Windows build had
  drawn a copy of that dialog with egui; on Windows it now runs the system's own `PageSetupDlgW` (from a message posted
  to the frame, never inside a frame), flagged the same way: there is no printer button (Windows 11 leaves it out for
  the disabled-printer flag) and the paper group is greyed (the user's answer of 2026-12-02), margins in hundredths of
  a millimetre and orientation are the dialog's; OK stores them in the same `Print Parameters` keys (margins that
  overlap or leave the paper keep the old ones). The dialog's sample shows the active document's first page, laid out
  for the margins and the orientation the dialog shows at that moment (it follows every keystroke), instead of the
  stock bitmaps; with no document the stock sample stays. With no printer installed the dialog cannot open: a message
  box «Для параметров страницы нужен принтер. Установите принтер в Windows.» says so, and nothing else opens; any other
  failure of the dialog (a broken printer driver) shows a box with comdlg32's error code instead of doing nothing.
  Linux and macOS keep our egui page setup. Reason: the system dialog is the original's dialog, not a copy; showing
  our page in its sample tells what the margins do to the printout; the user's decisions of 2026-12-01 / 12-02.
- **Printing to a PDF file is vector, and «Сохранить в PDF…» is a command on every platform (#263).** The original
  prints every page as one bitmap (the oscillogram's slice a ~136 ppi picture stretched onto the page), and our build
  copied it: the PDF file made by the print dialog's «Файл PDF…» entry held one page-sized RGB image a sheet, so lines
  were blocky, text could not be selected or searched, and a file was hundreds of kilobytes for a short record (about
  300 KB for the demo at 150 dpi; the real 300 dpi is larger) and now about a third of that (108 KB for the same job).
  Now the pages are drawn as vector (lines, polygons, translucent regions, clips, gradients) with the text as real
  text: our own fonts are embedded as subsets with a map back to Unicode (Cyrillic, a tab, a thin space and a char no
  font has all extract as they were drawn), at the sheet's size in points, the printable area where the margins put
  it. The command «Сохранить в PDF…» sits after «Печать» in the application menu's print submenu (enabled with a
  document; the quick-access print menu it once shared went in 0.8.0): it uses the document's stored «Диаграмма» ticks and the page
  setup's margins and orientation on the paper and pages chosen in its dialog (#336), makes the pages first and then
  asks for the file name; the print dialog's «Файл PDF…» entry is gone
  on Windows, Linux and macOS. On Linux and macOS the job handed to CUPS (`lp`) is the same vector PDF. Reason: smooth
  lines and real text on paper and in PDFs is what the user asked for (2026-11-30); a save command does not belong in
  a printer list (the user's answer 4, 2026-12-01; all platforms by the controller's ruling (b)).
- **Windows: «Печать» is the system's print window, with a live preview and our five ticks, and it prints vector
  (#263).** The original's «Печать» is MFC's print dialog (template 347: the printer list and its «Свойства...»,
  «Параметры страницы», the five «Диаграмма» checkboxes, «Предварительный просмотр»), and it prints every page as one
  bitmap through GDI (the oscillogram's slice a ~136 ppi picture stretched onto the page, `0x405970`); our Windows build
  had copied both. Now Ctrl+P, the application menu's «Печать» and the preview's «Печать» open the Windows 10
  / 11 print window for our frame (from a message posted to the frame, never inside a frame): the printer, copies, pages
  (all, or a custom set, which ours applies: Windows passes it but would print every page), paper, orientation, and
  duplex and colour where the printer offers them, with the five «Диаграмма» ticks among its options as switches — a
  change is kept on the document at once, as the old dialog kept its checkboxes, and redraws the preview. The window's
  live preview shows exactly what prints. The pages are printed as vector through Direct2D (lines, polygons, translucent
  regions, real text in our own fonts), so a PDF made by «Microsoft Print to PDF» has selectable and searchable text and
  no page-sized picture. The orientation chosen in the window is that print's only (the page setup keeps its own); the
  margins are the page setup's. There is no «Свойства...» of ours: the driver's settings are in the window («More
  settings»). One print at a time: «Печать» does nothing while the window is up or its pages are being made. Where the
  print window cannot be had (Windows older than 10 1703) «Печать» shows MFC's failure box «Не удалось запустить задание
  печати.»; «Сохранить в PDF…» still works. Our preview (anti-aliased since #334) lays the pages on the default printer's paper. Linux
  and macOS keep our print dialog. Reason: smooth lines and real text on paper, and the system's window with its page
  preview, are what the user asked for (answers 2 and 5, 2026-12-01).
- **Windows: the printing status window is not modal, and shows the page of the pages (#263).** The original shows MFC's
  printing dialog while GDI prints: modal over the disabled frame, with the document, «Стр. n», the printer and its
  port, and a cancel button. The system print window closes as soon as Print (or the driver's file name) is accepted and
  Windows then shows no progress and no way to cancel. Ours shows a small window of the same look while the pages are
  made, with the document, «Стр. n из m» (the page being made of the pages to print) and «Отмена»; the frame stays
  usable (no other print starts meanwhile), and the window takes the keyboard once, when our program holds the
  foreground (never from another program, and not again after the user goes back to the frame); there are no printer and
  port rows (the print window does not tell the program the printer). «Отмена» (a click, Enter, Space or Esc) stops
  between pages and cancels the print system's document (the system drops the job; a file printer such as «Microsoft
  Print to PDF» keeps an empty file, or the part it had already written: a clone showed both). As the frame stays
  usable, the program can be closed while the pages are made: that cancels the print the same way, with no message,
  instead of ending the process with the job half made. Reason: the user's answer 6′ (2026-12-02), after the print
  window's behaviour was measured in a clone.
- **Page 1's header lines are as far apart as on every other page (#263).** The original spaces the header's three lines
  by a pitch T that it measures, on the first printed page and in its preview, from the printer's stock font (the height
  of «A», measured before it selects its own Arial and never restored, `0x405ce1`); later pages use 12 screen pixels. On
  a printer whose stock font is larger or smaller than that, page 1's header is spaced differently from the rest. Ours
  uses 12 on every page, in the preview and on every platform. Reason: Windows printing now goes through the system
  print window, which gives the program no printer device context to measure, and our preview must show what prints; a
  measurement taken before the header's own font is set is not a rule worth keeping (the design of #263, 2026-12-02).

- **The print previews are anti-aliased (#334).** The original's previews (its preview window, the print window's pages,
  the page-setup sample) were GDI bitmaps: 1-pixel pens without anti-aliasing, the page shrunk to the screen, so a
  smooth curve (a sine of one period in a dozen pixels) came out ragged, its peaks of different heights. Ours: every
  preview is one raster path (`App::preview_canvas`): the page is laid out at 110 dpi (or the shown resolution when that
  is finer, so the header, footer and frame keep their places), its series are the smooth paths the vector print uses,
  no pen is thinner than one pixel of that layout, and the page is drawn at about three samples a shown pixel and
  averaged down (coverage anti-aliasing), so lines and polygon edges are smooth and the lines keep their ink. A small
  preview shows lighter lines, not a heavy box (the page's true proportion). Our preview keeps the laid-out sheet and
  only re-averages it when the window is resized. The print, the PDF and the screen views are unchanged. Reason: the
  previews should look like the vector print; supersampling with an area average and a minimum one-pixel pen is the
  usual cure for thin lines that vanish or go grey when drawn thinner than a pixel.
- **«Сохранить в PDF…» asks for the pages and the paper first (#336).** The original has no such command (it prints
  through MFC's print dialog, and our «Сохранить в PDF…» saved every page on an A4 sheet). Now a small dialog in
  the program's look comes before the file dialog on every platform: «Страницы» (all, or a range typed as in the
  Windows print window, «2-3,9-11», the document's page count shown; an empty, malformed, zero, reversed or
  past-the-end range refuses OK and says why) and «Бумага» (A4, A3, A5, B5, Letter, Legal, Tabloid; the default
  printer's paper when it is one of them, else A4). The pages are made for that paper, with the page setup's margins and
  orientation and the document's ticks, and only the range's pages go into the file, each keeping its own number in the
  header and footer. Enter is OK, Esc Отмена (nothing is made, nothing written). The choice is kept for the rest of the
  session, not in the settings file. Reason: the user asked for what the print window offers (2026-12-03).
