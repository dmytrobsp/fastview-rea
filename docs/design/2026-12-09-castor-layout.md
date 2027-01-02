# The CASTOR layout, flat look and languages (#92, new issues)

Status: **approved by the maintainer on 2026-12-09** («Затверджую, починай»), with the icon sheet.

The maintainer drew the new main window in Adobe Illustrator (`Castor Layout.pdf`, 1920 × 1080, kept locally) with a
numbered guide (`LayoutGuide.md`, kept locally). The picture: [layout.png](2026-12-09-castor-layout/layout.png).
Cyan numbers name the functions below; black outlines around buttons only mark their bounds (not the final style);
magenta squares mark where an icon goes. References: the flat look mock-ups the maintainer liked
(https://claude.ai/artifact/BajVubuoE4AcujWhci9hVJ — "Main window — flat light", "Dialog — light"), the icon sheet
with a 1:1 ribbon preview (https://claude.ai/artifact/2Tp2jQEuiS23kNUQTwCWR8). Both are private to the maintainer;
the tokens and sizes needed to build are copied into this file.

## Intent (the maintainer's words, 2026-12-04 / 12-09, translated)

- "The flat style I like, but there will be no dark theme" (#91 closed). "I want to change the layout of the whole
  UI" — drawn in a vector tool, now delivered.
- "Pink squares in some places and buttons are where icons go — create them yourself following the function's
  description; the main program icon I will draw myself."
- "Use the fonts that are in the PDF" — **Inter** (interface) and **Roboto Mono** (channel values, status-bar
  values).
- Languages: "It would be good to have a localisation file that can be edited, and to add your own languages from a
  template, but so that the layout does not break and words do not overflow set bounds; for now Ukrainian and
  English." Russian is dropped ("only UA and EN").
- Functions not yet existing or still to be described (17, 23, 29, 30–32, 35, 41, 42, 45): **disabled buttons** with
  a "coming later" tooltip, each a GitHub issue; 30 and 31 do today's «Область» / «Момент времени» until described.
- Functions today that are not on the layout: rectangle zoom, reset to the original size and the level line "will
  be reworked" — until then they stay in the channel context menu; the first-harmonic value mode moves into 17 (any
  harmonic, normalisation, % or absolute); "11 will be a toggle"; the quick-access toolbar goes; one style only.
- Discrete row height: "it will depend on the scale (on my 2K screen today's sizes are too small)".
- Status bar: the visor fields "are added when the corresponding visors are switched on".
- Channel colour: "by default all [names] black; the context menu gets a function to change the colour of the name
  and of the curve separately".
- Bundled demo record and characteristic library: "two versions by language".
- #155 (graph scaled with the OS display scaling) is done after this layout, on top of it.

## Goals

1. The main window as drawn: own title bar, a one-row ribbon without tabs (groups Файл · Діаграми · Вигляд
   осцилограми · Редагування · Аналіз РЗА), the record tabs, the new channel header panel, discrete rows, the status
   bar.
2. A flat light look throughout (main window, panes, dialogs, menus, tooltips).
3. Inter + Roboto Mono bundled and used everywhere (screen and print).
4. Every user-visible text in a language file (Fluent `.ftl`): Ukrainian and English shipped; more languages added
   from a template; fixed slots never overflow.
5. Our own icon set (vector, crisp at any scale), approved by the maintainer before it is built in.

## Non-goals

- No dark theme; no other looks.
- New functions behind the disabled buttons (each its own issue).
- The File menu's new content (the maintainer will draw it; until then today's menu, restyled).
- #155: the graph and the chrome scaled by `pixels_per_point` (next, on top of this).
- User-resizable channel panel (a later issue if wanted).

## Constraints (binding)

- Behaviour of every existing function stays unless this design says otherwise.
- **Scaling model (unchanged here):** the app keeps one point per device pixel (`main.rs` sets `zoom_factor` to the
  device zoom); chrome sizes go through `dpi::s / font / img / measured` as today; the lanes stay in device pixels.
  The sizes in this file are at 100 %; #155 changes the model afterwards.
- No raster images for the UI: icons are painted vectors (`icons.rs`). The Windows exe / window icon keep
  `icon_art.rs`'s logo until the maintainer's icon arrives; the title-bar slot shows it meanwhile.
- Licences: Inter (OFL 1.1), Roboto Mono (Apache 2.0), `fluent-bundle` (Apache 2.0 / MIT); licence files ship next
  to the fonts. Static TTF instances only (see §5).
- Text that is file data or file syntax is never translated (§6.4).
- The new layout replaces the old looks: each unit deletes or rewrites the pixel tests of the looks it replaces and
  keeps the behaviour tests.

## 1. Window structure (top to bottom)

| Part | Height (100 %) | Notes |
|---|---|---|
| Title bar | 49 | the program icon, "CASTOR" (Inter SemiBold 16.7, letter-spaced 0.08 em), flat minimise / maximise / close; the free area drags the window (`winframe.rs`, `resize_edges` stay). The OS window title (taskbar) stays "CASTOR - <record>"; our row shows only "CASTOR", the record is named on its tab. With `FV_SYSTEM_TITLEBAR` the row is not drawn. |
| separator | 1 | `line` |
| Ribbon | 137 | buttons in the band 13–123, group captions under them (Inter 12, `muted`); 1 pt vertical separators between groups |
| separator | 1 | |
| Record tabs | 28 | 43: a tab per open record, as the entry of 2027-01-01 at the end has it (until 0.12.0: a strip of 23, tabs 162 × 19, a colour per record) |
| Channel area | rest | 44–46, the time ruler right under the last lane (pinned to the bottom when the lanes fill the view) |
| Status bar | 18 | 47 |

Goes with the tab row: `ToggleRibbonMin` (double-click a tab) and the «Свернуть ленту» menu; the Office orb; the
quick-access toolbar and its customise menu; the «Стиль» menu, `SetSkin`, `ApplicationLook` and the nine looks of
`theme.rs` (one palette remains). The print-preview ribbon (`ribbon_preview`) keeps its role in the same one-row style,
with a «Назад» (back) button at its left where the File button is.

**Narrow windows** (the ribbon is 1335 wide; the window minimum is 866; the maintainer's decision of 2026-12-11): the big
buttons («Файл», «Канали», «Створити», «Аналіз РЗА») never shrink. (1) Діаграми collapses into one drop-down (group icon
= its first button's icon, label = the group caption); (2) if the ribbon still does not fit, it scrolls horizontally, by
the arrow buttons at both ends and by the mouse wheel over it (a vertical wheel or a horizontal swipe; nothing else
scrolls with it). Редагування does not collapse, so «Створити» stays a big button. Groups 1–4 and 42 have no caption.

## 2. The ribbon, item by item

Button kinds: **big** 82 × 95 (icon 56 in the 66 box, label Inter 13 below), **small** 28 × 28 (icon 21 or a text
label Inter 12.5 / 8–10.5 for two-line labels), **slider** 28 × 61, **drop-down** 64 × 28. Gaps 10 between small
buttons, 20 between columns of a group.

| # | Button | Kind | Does | Today | Change |
|---|---|---|---|---|---|
| 1 | Файл | big | the application menu | app menu in `ribbon.rs` | restyled; "Стиль" removed |
| 2 / 3 / 4 | Undo / Redo / Save | small icon | `Undo` / `Redo` / `Save` | exist | moved here |
| 5 | Векторна | big | vector diagram pane | `TogglePane` | — |
| 6 | Частотна | big | frequency diagram pane | `TogglePane` | — |
| 7 | R/X | big | circle (impedance) diagram pane | `TogglePane` | — |
| 8 | Диференц. | big | differential diagram pane | `TogglePane` | — |
| 9 | Канали | big | channels dialog | `ChannelsDialog` | — |
| 10 | -A | small text, toggle | hide / show analog channels | partial | new command (§2.1) |
| 11 | -D | small text, toggle | hide / show discrete channels | `Discrete(1)` / `(0)` | one toggle |
| 12 | -C | small text, toggle | hide / show unchanging channels | `Discrete(2)` (discrete only) | analog too (§2.1) |
| 13 | Prim. / Sec. | slider | primary / secondary values | two buttons | one slider |
| 14 | Kст | small text | transformation-ratio dialog | `Coefficients` | "ст" drawn as offset small text |
| 15 | Instant Values | small text | selected channels → instantaneous | `SetValueMode` | — |
| 16 | RMS | small text | selected channels → RMS | `SetValueMode` | — |
| 17 | DFT | small text | harmonics settings window | missing | **disabled** |
| 18 | Min Max | small text, toggle | Min / Max rows of all channels | `StatsRow(0)` | — |
| 19 | RMS | small text, toggle | RMS row of all channels | `StatsRow(1)` | — |
| 20 | H₁ | small text, toggle | first-harmonic row of all channels | `StatsRow(2)` | U+2081 from Inter |
| 21 | -DC | small text | remove DC on selected channels | `ToggleFlag(RemoveDc)` | — |
| 22 | -1 | small text | invert selected channels | `ToggleFlag(Invert)` | — |
| 23 | Lim. | small text | «Границі відображення» for the selected channels (0.12.0); off without one | missing | `Limits` |
| 24–26 | vertical visor 1–3 | small icon, toggle | show / hide | `ToggleVizir(0..2)` | icons in the visor colour |
| 27–28 | horizontal visor 1–2 | small icon, toggle | show / hide | `ToggleVizir(3/4)` | icons in the visor colour |
| 29 | bind | small icon, toggle | a horizontal visor moved by the mouse stands on the nearest peak (0.12.0) | `BindVisors` | the program's, `View/BindVisors` |
| 30 | interval mark | small icon | today's «Область» | `CommentMode(3)` | until described |
| 31 | time mark | small icon | today's «Момент времени» | `CommentMode(1)` | until described |
| 32 | T | small icon | text mark | missing | **disabled** |
| 33 / 36 | vertical zoom in / out | small icon | selected lanes, or all when none selected | global only | per lane (§2.1) |
| 34 / 37 | horizontal zoom in / out | small icon | all channels | `ZoomX` | — |
| 35 | 100% ▾ | drop-down | channel-area scale | missing | **disabled** (with #155) |
| 38 | Створити | big | Quick analysis today | `QuickAnalysis` | — |
| 39 / 40 | copy / paste | small icon | `Copy` / `Paste` | exist | — |
| 41 | sync | small icon | synchronisation | merge bar only | **disabled** |
| 42 | Аналіз РЗА | big | relay-protection analysis | missing | **disabled** |

A **disabled** button is drawn at 40 % opacity, ignores clicks, and its tooltip says «З'явиться в наступних версіях» /
"Coming in a later version". Buttons of real functions are disabled (same look, normal tooltip) when they cannot act:
no record open; 10 / 12 with no analog lanes; 11 with no discrete lanes; 15, 16, 21, 22 with no analog selection.
Tooltips: title + one sentence, from the language file, in the flat style (no Office-2007 tooltip frame).

Keytips: kept for the File menu and the print preview only, as today (F10). Keytips for ribbon-body buttons are a later
issue; their letters will be Latin-only.

### 2.1 Behaviour changes

- **10 -A**: sets the visibility flag (the one the channels dialog sets) off for every analog lane — record channels,
  computed (formula) channels and groups; pending pasted lanes are not touched. Pressed again, shows exactly the lanes
  it hid (remembered until another visibility change is made by other means; then it shows all analog lanes).
  Checked while every analog lane is hidden. Hidden lanes leave the selection, as `Discrete` does.
- **11 -D**: the same for discrete lanes; replaces «Скрыть / Показать дискретные».
- **12 -C**: hides every lane whose displayed samples never change over the record: discrete as today; an analog lane
  whose every finite sample equals the first finite sample (NaN ignored; all-NaN counts as unchanging); a group is
  unchanging only if all members are. Pressed again shows the lanes it hid. Checked while its hidden set is non-empty
  and still hidden.
- **13**: a two-position slider, «Prim.» up, «Sec.» down; a click anywhere flips it.
- **33 / 36 (per-lane height):** each analog lane gets an optional height factor in `Doc` (default none = follows the
  global `y_analog`). With a selection, ×1.3 / ÷1.3 applies to the selected lanes' factors (clamped to the existing
  height limits); with none, the global `y_analog` changes as today and the factors stay. Alt+wheel follows the same
  rule. «Вернуть к исходному размеру» in the context menu clears the selected lanes' factors (and the window zoom as
  today). Factors are saved in `.set` with the other per-channel view state; printing uses them.
- **Context menu of a channel gains** «Прямокутне збільшення» (the rectangle zoom, `RectZoom`), «Лінія рівня»
  (`CommentMode(2)`), «Колір назви…» and «Колір графіка…» (§3.1). It keeps «Перша гармоніка» and «Повернути до
  початкового розміру». (Until 0.12.0; the menu of now: the entry of 2027-01-02 at the end.)

## 3. The channel area

### 3.1 Analog channel header (44)

Panel width: computed from the content as today (`stats_columns`), but never below **274** at 100 %; not
user-resizable. Text Roboto Mono 15.7 (em-sized, §5). Rows (row height 20):

```
ChannelName1        xxxx.xxx X      ← name, then the value at vertical visor 1 with its unit
RMS:                xxxx.xxx X      ← while 19 is on
H1:                 xxxx.xxx X      ← while 20 is on
Min:                xxxx.xxx X      ← while 18 is on
Max:                xxxx.xxx X      ← while 18 is on
[xxx.xxx, xxx.xxx]  [-DC] [-1] [RMS] ← range (while 23 is on, later) and the per-channel state markers (shown only while on)
```

- **Numbers**: today's formatting (`stats_value_text`: SI prefixes, significant digits, E-notation for extremes);
  the value column is right-aligned at 9 characters, the unit column 4 characters, so the name gets what the measured columns leave
  (fewer than 16 at 274: see the 2026-12-11 deviation note at the end); a longer name is cut with "…" (tooltip has it). A wider panel (from longer values) gives the name more room.
- **State markers** (24 × 24, text Inter 11; the maintainer, 2026-12-10): -DC (DC removed), -1 (inverted), RMS (shown as
  RMS), each shown only while on for this channel, outlined in `text` with no fill; a click turns that function off
  for this channel (a group: shown while any member has it, the click clears it on every member). They are switched
  on from the ribbon (21 / 22 / 16) or the context menu.
- **State indicators** that today are glyph boxes and have no button stay as small `muted` text chips left of the
  markers, shown only while on: «↕» window zoom, «K» ratio applied, «H1» first-harmonic mode, «#» ADC counts.
- **Colour**: names are black by default. Two per-channel colours, both in the context menu: «Колір назви…» (new, saved
  in `.set`; default `text`) and «Колір графіка…» (the curve colour, today's colour dialog). The old name frame in the
  channel colour goes.
- **Lane height**: `max(lane height, need)`, `need` = 8 + 20 × (1 + shown stat rows) + 30 (the marker row, always reserved so lanes do not jump).
  Group lanes: each member gets its name / value line and its stat rows (no toggles per member; the group's toggle row
  acts on all members); stride = 20 × (1 + stat rows), plus one toggle row for the group.
- **Selection**: the selected lane's header gets the `checked` fill; no alternating lane background on screen.
- **Grid**: light vertical grid (`grid`) in the plot, as drawn.

### 3.2 Discrete channel row (46)

(The height, the bar, the font and the colours are other ones since #630: the last entry of the log.)

Name on the left (Roboto Mono 15.7), the value at vertical visor 1 (0 / 1) right-aligned in the panel, «−» after the
name while inverted. The plot: a **solid bar** in the name colour where the signal is 1, nothing where it is 0;
transition ticks when zoomed out (as today, `digital_shapes`); a selected row's bar uses `accent`. Height 47 at 100 %,
scaled with the chrome (`dpi::s`) — so the hit tests, the bar middle and print paging read the height from one
function, not the `DIGITAL_H` / `top + 10` constants.

### 3.3 The extra time axis (45)

Built in 0.11.0 (#357): [2026-12-29-diagram-windows.md](2026-12-29-diagram-windows.md), §6.

### 3.4 Time ruler

Directly under the last lane; when the lanes are taller than the view it is pinned to the bottom of the view (as
today). Major ticks with labels "value unit" (Roboto Mono 10), minor ticks between, as drawn. The difference band
(«Разница между визирами») stays above it, restyled.

### 3.5 Status bar (47)

A field per shown visor: «Верт. візор N: xxx ms» for each shown vertical visor, «Верт. інтервал: xxx ms» while two or
more are shown (visor 2 − visor 1); «Г. візор N: xxx.xxx X» and «Г. інтервал: xxx.xxx X» the same for the horizontal
ones. Labels Inter 12, values Roboto Mono 12. The right-click configuration menu and toasts stay; «Готово» / messages
appear at the right end.

### 3.6 Other parts not in the drawing

Scroll bars, the merge bar, docked panes and their captions, the difference band, visor badges (В1 / В2 / ГВ1 become
language keys: «В1» / "V1"), pop-up menus and tooltips: restyled with the tokens of §4, same places and sizes.

### 3.7 Print

Print paints through the same lane code (`printout.rs`). On paper: the same header with Roboto Mono, the per-channel
toggles printed as plain labels only while on (no buttons), the state chips as on screen, no selection fill, no hover;
the 274 minimum panel scales with the page as the panel does today; discrete rows use the same height function.

## 4. The look

| Token | Value | Use |
|---|---|---|
| text | #1B1F24 | text, default name colour (discrete bars until #630) |
| muted | #5B6470 | group captions, secondary text, chips |
| icon | #3B4350 | icon strokes |
| line | #B3B3B3 | separators |
| grid | #D8D8D8 | plot grid |
| sunken | #F1F3F6 | hover fill, inputs, slider track |
| border | #D5DAE1 | button and slider outline at rest |
| pressed | #E4E8EE | pressed fill |
| window | #FFFFFF | backgrounds |
| accent | #2563EB | focus ring, checked outline, selection |
| checked | #E3EBFC | checked fill, selected header |
| v1 / v2 / v3 | #DC2626 / #2563EB / #16A34A | visor colours (today's red / blue / green) |
| phases | #B7860B / #15803D / #DC2626 | A / B / C defaults |

Buttons: a pale 1 pt `border` outline at rest (the maintainer, 2026-12-09: buttons were sometimes hard to tell
apart without it), radius 6; hover `sunken`; pressed `pressed`; checked `checked` fill + 1 pt `accent`
inset outline, text and icon keep their rest colours (the maintainer, 2026-12-10); disabled 40 % opacity. Slider: `sunken` track radius 7, a white knob with a
small shadow. Drop-down: `sunken` fill. Dialogs keep their layout grid (dialog units from the new font's base units)
with the tokens; menus and tooltips flat (white, 1 pt `line` border, radius 6).

## 5. Fonts

- **Inter** Regular + SemiBold (SemiBold maps to the existing `FontFamily::Name("bold")`); **Roboto Mono** Regular +
  Italic as `FontFamily::Monospace` (channel values, ruler, status values). Static TTF (glyf) instances of pinned
  versions in `assets/fonts/` with `OFL.txt` / `LICENSE`; not variable fonts, not OTF/CFF (ab_glyph, ttf-parser,
  krilla subsetting and DirectWrite all want static glyf).
- **`em_sized` stays and is generalised** to every bundled face (egui sizes a face by ascent − descent; the drawing's
  sizes are em sizes); print's `y_offset_factor` handling follows.
- Tahoma, Tahoma Bold and `fontfix.rs` go; DejaVu Sans stays as the last fallback (symbols).
- Print (PDF and Direct2D) uses the same faces; the tests that name or measure Tahoma (`pdfout` tests, `d2d` tests,
  `vector.rs`, the status-bar / tab width tests in `main.rs`, `diagram.rs`'s `tahoma13_width` table and the
  Arial/Tahoma cell formulas in print) are rewritten against the new faces by the fonts unit.

## 6. Languages

### 6.1 Mechanism

Fluent `.ftl` files read with **`fluent-bundle`** directly and a small loader of our own (about 150 lines). The
egui-specific crate [egui-i18n](https://docs.rs/crate/egui-i18n/latest) was considered and rejected: its language is
global static state (parallel tests would switch it under each other — the project keeps the DPI thread-local for
the same reason), it treats every `.ftl` file name as a language, and its override rules are unclear.
[rust-i18n](https://docs.rs/crate/rust-i18n/latest) compiles TOML / YAML in and loads from disk only behind a
feature, without plurals. Fluent gives translators comments, parameters and plural forms (Ukrainian needs three:
«1 канал, 2 канали, 5 каналів»).

- The current language is **process-wide** (set by the app, read by every thread, so worker threads that write
  interface text see it), with a **thread-local override** for tests and scoped uses, so parallel tests do not
  interfere (changed from thread-local only after unit a's review, 2026-12-09); `tr("key")` / `tr_args("key", args)`
  return `String`.
  `set_use_isolating(false)` (no U+2068 / U+2069 marks, egui would draw boxes).
- Shipped: `uk.ftl`, `en.ftl` compiled in. English is the fallback for a missing key.
- User languages: `<code>.ftl` files in `languages/` in the settings folder (and next to the executable, for a
  portable copy). A file with a shipped code overrides that language **key by key** (`add_resource_overriding`).
  The template lives in `languages/template/en.ftl` (not scanned as a language): every key, English text, a comment
  per key naming where it appears and its slot; written on first run and by a menu command «Створити шаблон мови».
- The choice: Settings, «Мова / Language»; default from the OS language (Ukrainian → `uk`, otherwise `en`); applied
  at once. On a switch, everything cached as text is rebuilt: status panes, status and toast texts, the ribbon's
  width cache (keyed by group id, not title), tips; `&'static str` tips and `MSG_*` constants become keys.
- Latin labels of the drawing (Instant Values, Min Max, DFT, Lim., Prim., Sec., RMS, -A, -D, -C, -DC, -1, Kст, H₁)
  are keys too, with the drawn text as both the `uk` and `en` value; the two "RMS" buttons (16, 19) have two keys.

### 6.2 Overflow

Every text in a fixed slot goes through one helper: shrink the font down to 85 %, then cut with "…" and show the full
text in the tooltip. A **slot registry** (one Rust table: key → slot width, font, size) drives the helper, the
template's comments and a test that lays out every registered key of every shipped language at every DPI step and
fails if a shipped text needs the cut. Strings with parameters are checked by their label part. Dialog-template
statics are registered as slots of their template rectangle.

### 6.3 Units

Recognised units are kept canonical (`Shown` stores the canonical unit, not text); the GUI formats them in the UI
language (uk «кВ», «А», «Гц», «мс», «в.о.»; en "kV", "A", "Hz", "ms", "p.u."). Unrecognised units are shown as the record
has them. The unit parser keeps accepting Cyrillic and Latin spellings.

### 6.4 What is not translated, and what is written

- Not translated (file data / syntax): channel, station and device names from records; names in `.set` / `.fvb`
  files; the unit parser's spellings; open-file filter patterns (only their labels translate). The sentinels «Не
  учитывать» / «Не использ.» (compared in `addformula::build` and `quick_ui`) become an enum before translating.
- Text we generate and write (generated channel names such as «Канал{n}», quick-analysis names, the merged record's
  header, « (Местное время)», CSV headers, the print header / footer, clipboard text): written in the UI language at
  the moment of writing; after that it is data.
- Bundled data in two versions by language (the maintainer's answer): `assets/demo/` (the demo record: station, channel
  names) and `assets/library.fvb` (block names) as `uk` and `en` versions; the program opens the one of the UI
  language (English when there is no version for a user language).
- Russian text is removed from the interface; the old `.set` / `.fvb` files keep working (names are data).

## 7. Icons

Proposed on the icon sheet (link above) and approved by the maintainer before they are built: painted vectors on a 24
grid, 1.5 strokes, `icon` colour, phase / visor / accent colours where the meaning is a colour. Generic symbols
(undo, redo, save, copy, paste) follow Lucide's shapes (ISC); the others are ours (vector diagram: phasors A / B / C;
frequency: spectrum bars; R/X: circle characteristic on R–X axes; differential: two-slope characteristic; channels:
two waveforms over a discrete signal; create: waveform with "+"; sync: two waveforms aligned; relay-protection
analysis: shield with a fault mark; bind: a horizontal visor attached to a curve peak; visors, marks and zoom: the
maintainer's glyphs on the same grid). `Mini` and `paint_mini` move from `ribbon.rs` into `icons.rs`.

## 8. What stays, what goes

- Goes: the nine looks and the «Стиль» menu; the orb; the quick-access toolbar; the tab row, ribbon minimising and its
  menu; the status glyph boxes in channel headers (replaced by toggles and chips); the name frame in the channel
  colour; Tahoma and `fontfix.rs`; Russian interface text; «Показать дискретные» (folded into 11); the persisted
  `ApplicationLook`; the window-dump state `skin<k>`.
- Stays: every command; docking panes; MDI groups; dialogs (restyled); printing (fonts and header change); keyboard
  shortcuts; keytips for the File menu and the preview.
- New persisted keys: language; per-lane height factors, name colours and name formats (in `.set`); `status_hidden` is migrated to
  the new field set.

## 9. Verification

- Unit tests: §2.1 commands (visibility sets, -C detection with NaN and groups, per-lane heights, selection); slider
  and toggle states; the slot-registry overflow test; the loader (fallback, key-by-key override, template not a
  language, plurals); unit formatting per language; the sentinel enum.
- Headless window dumps at 1920 × 1080 and 1280 × 720 (the second shows the narrow-window steps), one per language
  (`FV_WINDOW_LANG`), compared with the drawing by eye.
- A Windows clone smoke run: open, every button, print preview and a PDF, a language switch, a user `.ftl` file.
- The maintainer reviews screenshots before the milestone closes.

## 10. Units and order

One pull request each into `milestone/0.8.0`:

| Unit | What | Touches mostly | After |
|---|---|---|---|
| a. i18n core | thread-local loader over fluent-bundle, `uk` / `en` with first keys, the fit helper, the slot registry and its test | new files | — |
| b. fonts | Inter + Roboto Mono, generalised `em_sized`, `fontfix` removed, font-dependent tests rewritten | `main.rs::app_fonts`, `assets/fonts`, `vector.rs`, `pdfout`, `d2d` tests, `diagram.rs` | — |
| c. palette | `Skin` collapsed to the tokens; Style menu, `SetSkin`, `ApplicationLook` removed; keytip boxes, splitters, panes tokenised (the ribbon's structure untouched) | `theme.rs`, `views.rs`, `keytips.rs`, `printout.rs` | — |
| d. icons | `Mini` / `paint_mini` moved to `icons.rs`; the approved set painted | `icons.rs`, `ribbon.rs` (move only) | approval |
| e. commands | §2.1: -A / -D / -C, per-lane heights, context-menu entries, name colour model; no drawing | `app.rs`, `chansel.rs`, `oscgeom.rs`, fvb-core `.set` | — |
| f. ribbon + chrome | title bar, one-row ribbon, narrow steps, tooltips, preview ribbon, keytip scope | `ribbon.rs`, `tips.rs`, `print_ui.rs` | a, b, c, d (icons may start as placeholders) |
| g. status bar + tabs | §3.5, record tabs | `main.rs` | a, b, c |
| h. lanes + print | §3.1–3.4, §3.7 | `lanes.rs`, `oscgeom.rs`, `printout.rs` | a, b, c, e |
| i. dialogs, menus, panes | restyle with tokens | `dialogs.rs`, `popmenu.rs`, `views.rs`, dialog files | a, b, c |
| j. i18n sweeps | dialogs; quick analysis, finder, formula; fvb-core (units, sentinels, generated names); print and merge | many | a, and after the unit that last touches the file |
| k. language choice | settings entry, OS default, user files, template command, bundled demo / library versions | `settings`, assets | a, j |
| scaling | #155 on top | — | all |

f, g and h can run in parallel after a–c; e merges before h. New text in every unit after a is written as keys.

New issues to file after approval: localisation (UA / EN, user languages, bundled data versions); each disabled
function (17, 23, 29, 32, 35, 41, 42, 45); the rework of rectangle zoom, reset size and level line; marks 30 / 31 as
the maintainer will describe; the File menu's new content; keytips for ribbon-body buttons; a resizable channel panel
(only if wanted).

## 11. Decided / guessed / open

Decided (the maintainer): the layout and fonts of the PDF; flat light, one style; UA + EN with user languages;
disabled buttons for missing functions; 11 a toggle; the quick-access toolbar removed; H1 mode into 17; removed-from-
ribbon functions in the context menu until reworked; sizes at 100 % scaled with the display; status fields per shown
visor; black names with separate name / curve colours; bundled data in two language versions; #155 after.

Decided by the controller (from the builder's read): fluent-bundle with a thread-local loader; `em_sized` kept; panel
width from content with a 274 minimum, not resizable; per-lane height factors; state chips; print shows toggles as
labels; ruler under the last lane; the title row shows only "CASTOR"; narrow-window steps; keytips scope; the unit
order.

Guessed (the maintainer may correct on the screenshots): the button styles of §4; the chip glyphs; the narrow-window
steps.

### The maintainer's answers (2026-12-09)

- **Q1.** Rectangle zoom, reset size, level line, H1 mode: kept in the channel context menu until reworked (two of them
  are added there).
- **Q2.** Discrete row height: the drawing at 100 %, scaled with the display.
- **Q3.** Status bar: a field per shown visor and an interval per kind while two are shown.
- **Q4.** Channel colour: names black by default; context-menu commands for the name colour and the curve colour.
- **Q5.** Bundled demo record and library: two versions, by the UI language.

## The builder's read (2026-12-09) and the answers

A fresh builder read the draft against the code (worktree `milestone/0.8.0` at bb99b76) and raised 36 points; all are
answered in the sections above. In short: the scaling model (Constraints); the panel width (§3.1); Q1's premise —
rectangle zoom and the level line were not in the context menu (§2.1); vertical zoom is one global height (§2.1);
the status glyphs without buttons (§3.1); RMS vs first-harmonic mode (§3.1); units are canonicalised, not shown as
read (§6.3); -A / -C definitions (§2.1); ribbon minimising and keytips (§1, §2); the window title (§1); lanes and print
share one painter (§3.7); discrete rows (§3.2); the channel colour (§3.1, Q4); the number format and groups (§3.1);
the lane height (§3.1); selection (§3.1); parts not drawn (§3.6); the mock-ups linked (top); dialogs as their own unit
(§10 i); bundled data (§6.4, Q5); `em_sized` kept and static fonts (§5); font-dependent and pixel tests (§5,
Constraints); egui-i18n replaced (§6.1); file data and written text (§6.4); cached text on a switch (§6.1); the slot
registry (§6.2); the unit split (§10); narrow windows (§1); the dump's language variable (§9); persisted keys (§8);
the exe icon (Constraints).

## The maintainer's approval (2026-12-09)

The revised design and the icon sheet were approved («Затверджую, починай»), with one addition to the sheet: the
vertical separators between the ribbon's groups, as drawn (§1).
- 2026-12-09, after the approval: a pale outline (`border` #D5DAE1) on every button and the slider at rest (§4).
- 2026-12-09, unit a's review: the language is process-wide with a thread-local override (§6.1); the English label of
  «Аналіз РЗА» is "Protection" (the full name in its tooltip) so it fits the 82 pt big button; a key may have several
  slots in the registry.
- 2026-12-09, the maintainer (Windows at 165 %: the channel area's text is too small): the channel area's sizes (header
  fonts and rows, toggles, chips, panel minimum, discrete rows, ruler labels and ticks, band, badges) follow the
  chrome's scaling (`dpi::s` / `dpi::font`) in unit h already, not device pixels; #155 keeps the rest (one scaling
  model, the channel-area scale drop-down 35).
- 2026-12-10, the maintainer: a checked button changes only its fill and outline; its icon and text keep their colours (§4). The record tabs keep a 6 pt inset from the left edge (until 0.12.0).
- 2026-12-10, the maintainer: the -DC / -1 / RMS items in a channel header are state MARKERS, shown only while that
  function is on for the channel (not always-present toggles; §3.1 changes accordingly): drawn as in the layout — a
  thin `text` outline, radius 6, `text` label, no fill; a click on a shown marker switches its function off (with a
  tooltip); they are switched on from the ribbon (21 / 22 / 16 on the selection) or the context menu; printed only
  while on, as before.
- 2026-12-10: a group's marker shows while any member has the function on; its click turns it off on every member.
- 2026-12-11 (final review): §3.1's "16 characters at 274" no longer holds with the measured columns; the name gets the width the value and unit columns leave, cut with "…" and a tooltip as before.
- 2026-12-11, the maintainer (after the 165 % screenshots): (1) narrow windows collapse groups before shrinking buttons —
  first «Діаграми» becomes one big drop-down button labelled «Діаграми» (its four diagrams in the list); «Канали» and
  «Створити» stay big while they fit; buttons shrink only when collapsing is not enough (§1's narrow-window steps change
  accordingly); (2) the title bar has the standard Windows caption height (the system caption metrics at the current
  DPI, like other Windows programs), not the drawing's 49 pt scaled with the display.
- 2026-12-11, the maintainer: (1) channel names in a bold face (Roboto Mono Bold, OFL, added to the bundled fonts);
  (2) a smaller gap between the values and the panel's right edge (no wide empty band at large scales); (3) lanes are
  resized with the mouse like windows: dragging a lane's bottom border changes that lane's height (the per-lane height
  factor), or the heights of all selected lanes together when several are selected; (4) dragging the channel panel's
  right edge changes the panel width for all lanes at once (persisted as a view setting, in 100 % units; the 40 % cap and
  the plot's 60 % stay); header text size follows only the display scale and item 35, not the lane height.
- 2026-12-11, the maintainer: lanes can be reordered by dragging. Dropping a dragged lane ON another lane's middle merges
  them as today; dropping it BETWEEN lanes (near a border, with an insertion line shown) moves it there, including above
  the first and below the last lane; several selected lanes move together keeping their order; the order is saved with
  the other view state (`.set`).
- 2026-12-31, the maintainer (#627): discrete rows are moved as the lanes are and mixed with them: every row goes to any
  border. They are combined with nothing: a drag with a discrete channel in it, or a lane dropped on a discrete row, goes to
  the nearest border. Until a discrete row stands elsewhere they are below the lanes in the record's order.
- 2026-12-31, the maintainer (#556): combining and separating channels, by the menu or by a drop, are each one undo step, as
  a whole: with the display limits, the value modes and the smaller combined lanes that combining takes away.
- 2027-01-01 (#640): a plain press on one of several selected rows keeps them selected, and a drag moves them all; without
  a drag the row is selected alone when the button goes up. Ctrl, Shift and the right button act at the press, as does a
  press on a row that is not selected. Let go on the row pressed a drag moves nothing, however long the button was held.
- 2027-01-01 (#638): an undo leaves alone what its step did not change: the computed channels made, changed or deleted since,
  the ratios, how the channels are shown, the selection. A channel computed from one the undo takes away goes with it, and comes back with the redo.
  A channel that comes back and finds its name given to another one is called otherwise («Ub_2»), and every formula goes on
  reading the channel it was made over. A value mode chosen since channels were combined stays when that is undone.
- 2027-01-01, the maintainer (#655): hiding channels, showing them again and renaming one are undo steps, each as a whole,
  wherever they are done; inverting and the ratio are none. The undo of a hiding gives back the combined lane it took apart.
  All that followed the rename follows its undo and redo, what was made since too; a mark that the rename left without a channel is on
  it again. Between the two «Кодування» may have been changed, which is no step: a name of the file comes back as it reads now.
  A name typed by hand that a computed channel has been given since stays that one's, and the channel is called «Bus_2».
- 2027-01-01 (#674, #675): no computed channel gets a name that a channel of the record has in the file, renamed or deleted
  ones too (the settings keep both under it): the formula editor refuses it, everything else takes the next free one. When an undo or a redo brings such a
  channel back, the computed one gives way. The status line says which channel got another
  name than the one it had or was asked for, until the next undo or redo.
- 2027-01-01 (#692): a rename refuses the name of another channel, shown or in the file, as it reads in any code page that
  «Кодування» offers and in any letter case: formulas do not tell capital letters from small ones.
  The formula editor refuses a name in another letter case too, and names the channel it is like.
- 2027-01-02, the maintainer (#644, #350, #633): the channel menu is a new one. Buttons above, which show whether all, some
  (underlined) or none of the selected channels have a thing and leave the menu open: the values, the diagrams (with several of a type open
  their list, with «На всіх» / «На жодній»), the name's format; the two colours, which open their dialog. Below, what is done with the
  channels. What is nothing to any of the selected channels is not there; what cannot be done now is grey. The display limits are set by
  button 23 and go, with the lane's height, by «Повернути до початкового стану». The rectangle zoom is gone; a file it was used in opens with
  that range as limits. Delete on the oscillogram deletes the selected mark, else the selected channels.
  A double click on a name renames a channel of any kind, each of a combined lane by its own. A computed channel's new name is an alias:
  its definition keeps its name, which the formula editor lists and formulas may still say.
- 2026-12-11, the maintainer: printing follows the user's on-screen choices (item 35, the time scale, the dragged lane
  heights and panel width; not the Windows display scale), with a «Print at 100 %» checkbox in the print settings; the
  details are in the display-scaling design's last deviation line.
- 2026-12-11, the maintainer (after the narrow-window screenshot), **replacing the shrink step**: the big buttons
  («Файл», «Канали», «Створити», «Аналіз РЗА») never shrink. In a narrow window «Діаграми» collapses into one drop-down;
  if the ribbon still does not fit, it scrolls: the arrows at both ends, and the mouse wheel over the ribbon.
  «Редагування» does not collapse, so «Створити» stays a big button (the controller's reading of the maintainer's
  "«Канали» and «Створити» stay big", 2026-12-14).
- 2026-12-14, the maintainer (after the final screenshots): the gap to the right of the values is made smaller. A lane's
  unit column is as wide as the unit text that lane shows now (with its current prefix), so the units always fit; the
  values of different lanes need not line up, and a column may change width when the prefix changes.
- 2026-12-14 / 15 (#409, the controller's reading of the maintainer's 2026-12-09 decision that the name colour and the
  curve colour are set separately): a discrete channel's bar is drawn in its curve colour (black by default), not in
  the name colour (§3.2 "in the name colour" changes accordingly); the name colour colours the name only.
- 2026-12-21, the maintainer (#453): a channel's name can be bold, italic and underlined, any of them together, beside
  its name colour; names are plain by default (the 2026-12-11 bold face is no longer the default). The channel menu
  gets a submenu «Назва» with the three toggles, acting on every selected channel (on for all while one lacks it, off
  once all have it); the «Канали» dialog gets three columns «Ж» / «К» / «П» ("B" / "I" / "U") after the image columns,
  a cell per channel and a header click for all of them. The faces are Roboto Mono Bold, Italic and Bold Italic
  (bundled); the underline is a drawn line at the face's own underline position. The format shows wherever the name
  colour does (the header, the discrete row, the printed page), is saved per channel in the `.set` as `NameFormat`
  (a whole number: 1 bold, 2 italic, 4 underline; written only while the name is not plain; a file without it opens
  plain), and a change is an undo step.
- 2026-12-21, the maintainer (#454): the border between channel lanes is a darker solid line (`lane_border`,
  `#7D848E`) on screen and on paper, so it is not mistaken for a lane's zero line, which stays as it was (`#C8C8C8`).
- 2026-12-21, the maintainer (#453, round 2): the «Канали» dialog also gets a name-colour column («А» / "A" over a
  colour bar) after «Ж К П»: each channel's swatch; a click opens the colour dialog for that one channel. Colour
  changes become undoable: the name colour and the curve colour, from the menu and from the dialog, one undo step each
  and none when nothing changes. A `.set` `NameFormat` that is not a whole number 0–7 reads as plain.
- 2026-12-21, the maintainer (#453, review): a channel's name colour and name format go with it through
  copy-for-merge (the clipboard document's `name_color` and `name_format` keys, only while set; a format that is not
  0–7 reads as plain), onto the pasted lane, and from the pending lane into the merged channel by «Об’єднати».
- 2026-12-22, the maintainer (#454, #453 round 3): the lane border is painted over the grey vertical lines where they
  cross — the grid and the panel divider — on screen and on paper (the zero lines, curves, headers and visors stay
  over it). In the «Канали» dialog every mark (check box, greyed box, name-colour swatch) has one size, 13 px at 100 %
  scaled with the dialog, centred in its cell.
- 2026-12-22, the maintainer (#454 round 4): the lane border and the panel / plot divider are black — one token,
  `lane_border` = the `text` colour (there is no dark theme) — on screen and on paper; the grid stays grey (`grid`) and
  the zero line light grey. The border lies over the grid lines; the divider has the border's colour, so the short
  border pieces over it are gone.
- 2026-12-22, the maintainer (#469): the «Канали» dialog gets a curve-colour column between «Ж К П» and the name
  colour (its header a curve over the same colour bar as the name colour's «А»): each channel's swatch shows the
  colour its curve is drawn in, the automatic one included (a discrete channel's bar colour); a click opens the colour
  dialog for that one channel, the selection untouched, and its OK sets the colour exactly as «Колір графіка…» does
  (the same field and custom mark, the bar colour of a discrete channel), one undo step, none when the colour stays;
  `.set` and clipboard unchanged. A strip above the column headers holds a toggle «Форматування» ("Aa" and the text)
  at its right edge that shows or hides «Ж К П», the curve colour and the name colour together; it looks pressed while
  they are shown, is a Tab stop (Space / Enter toggle it), and the dialog's width follows the columns shown, its right
  edge kept so the toggle stays under the pointer (a window that grows past the work area's left edge moves back
  inside). Shown the first time; then as last left, kept in the program's settings (`ChannelsDialog/Formatting`, saved
  at once), never in the `.set`. An OK on the colour a channel already shows — from the cell or the menu — changes
  nothing: an automatic colour stays automatic, no undo step.
- 2026-12-31, the maintainer (#630, variant 4 of five drawings), **replacing the look of §3.2**: a discrete row is 24 high at
  100 % (it was 47), its bar 12 (22) on the row's middle, its name and value in 13 (the other lanes keep 15.7), all scaled as
  before. A bar without a colour of its own is grey, #7C8592, on the screen, on paper and wherever that colour is shown; the
  name stays black. The line between two discrete rows, one right under the other, is grey too, #8A919B; next to any other row
  it is the lanes' border. A colour given to a channel stays, black too.
- 2027-01-01, the maintainer (#647, a drawing of three approved), **replacing the record tabs of §1**: the strip is 28
  high and right under the ribbon's line, without the 6 of splitter brush between them (the merge bar keeps its own) and
  without an inset at the left. A tab is 50 wider than its name (14 before it, the ✕ 18.5 from its right end), 240 at
  most; the front one has a square outline over the strip's whole height, `accent` on `checked`, its name in semibold;
  the front tab of a tab group that is not the active one the same in `line` on `window`. After each other tab stands a
  divider 16 high, none beside the front one. Every tab has its ✕, which closes that record and changes nothing else:
  the active one stays active, also when the ✕ is in another tab group (of the active one itself: the tab after it in
  its group comes, or the one before it; with the group empty, the front one of the group before, or of the next). Names
  are 12.5, their numbers in Roboto Mono, on one baseline. Tabs that do not fit: the long names give way first, down to
  80 a tab, then tabs drop out and are reached through the ▾ list; those shown stay where they are as long as the front
  one is among them; under 110 only the front one keeps its ✕. The records have no colours of their own any more.
  A record with unsaved changes (the flag a close asks by) has a blue dot before its name, 6 wide, its middle 9 in; the name
  then starts 17 in and the tab stays as wide. The tab's tooltip and the ▾ list have the dot too.
  Ctrl+Tab and Ctrl+Shift+Tab go to the next and the previous record in the order of the tabs, over all tab groups, round at
  the ends, from an outside diagram window too; not under a dialog, with a menu or a list open, in the middle of a drag, or
  over the print preview. The view gets the keyboard; what was being typed goes to the record it was typed for.
