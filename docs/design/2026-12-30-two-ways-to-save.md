# Two ways to save: the parameter set, a new oscillogram

Issue: [#574](https://github.com/dmytrobsp/fastview-rea/issues/574). Milestone 0.11.0. Status: the maintainer's words of 2026-12-30; the builder's questions at the end.

## In the maintainer's words

> Просто зберегти — це збереження лише параметрів в .set, а зберегти як — це збереження в нову осцилограму з записом в неї нових
> каналів як самостійних і також запис решти параметрів змінених або доданих в .set.

> «Зберегти осцилограму як…» — повністю нова осцилограма, в якій всі розрахункові канали зберігаються як самостійні, а існуючі канали
> зберігаються без змін від функцій інвертований канал, прибрати постійну складову та вигляд у формі RMS або певної гармоніки: такі канали
> зберігаються як були в оригінальному файлі. Вставлені із інших осцилограм канали також зберігаються як самостійні. Приховані
> канали також зберігаються. Також додатково створюється файл .set, в який записуються параметри діаграм, які були відкриті перед
> збереженням (крім випадків, якщо вони були пусті), мітки часу, інтервалу і тексту (тобто все, що не можна зберегти в COMTRADE файл).

After Save As the new record stays in the tab. «Налаштування з файлу…» becomes «Завантажити набір параметрів…». All in 0.11.0.

## Today

- Save (menu, ribbon) writes the `.set` and the comment (`.hdr`) beside an unchanged record; a failure to write the `.set` is
  silent. After a merge on the original it opens Save As (#537).
- Save As writes the record without its computed channels (they stay formulas in the `.set`) and without channels that are pasted but
  not merged. Shown inversion, DC removal, RMS, harmonics and ADC counts are flags in the `.set`; the samples written are the stored
  ones.

## Save: the parameters only

1. It writes the `.set` beside the record's file, and the typed comment to its `.hdr` as today (a `.set` does not hold it).
   The record's own files are never written, whatever happened to the record. Exception, as today (#537): the record is gone from
   the disk, so it is written again from memory.
2. A `.set` that cannot be written is an error with a message; the modified mark stays.
3. The record was changed by a merge, or there are pasted channels: a `.set` cannot hold channels of another record. A box says so:
   «Зберегти як…» (default), «Лише параметри», «Скасувати». «Лише параметри» writes the `.set` without the pasted and the merged
   channels' sections and leaves the record marked modified. It replaces the direct opening of Save As after a merge.
4. A record with no file, or of a kind that cannot be saved onto: Save As, as today.
5. **Everything that differs from the original goes into the `.set`.** The builder makes a table of what a user can change on
   a record and its diagrams, and whether the `.set` holds it. Known gap: primary / secondary values. Each gap is closed or brought
   to the controller with a reason (visor places are looked at first).

## Save As: a new oscillogram

1. **The record's own channels**: their stored samples and their `.cfg` fields as in the file, hidden ones too. No flag has any
   influence on them.
2. **Computed channels** become channels of their own after the analog ones, in the order of the lanes. The values are the
   formula's (`Computed::raw`): without the channel's own inversion and DC removal, which stay flags in the `.set` like any
   channel's. Name (made unique when the record has it already), unit, ratio 1 / 1, a scale `a`, `b` that uses the whole range
   of the file's number type, so that a small value is not lost; NaN goes out as a missing sample where the format has one.
3. **Pasted channels** go in as «Об'єднати» would put them, at their place, without pressing it. When none has a higher sampling
   rate than the record, the record's own times and samples stay exactly as they were, to the last one; the pasted ones are
   resampled to them. With a higher rate the result is that of «Об'єднати», the own channels resampled: a COMTRADE file has
   one time axis. The size limit of a merge counts here too, and its refusal is the same.
4. **The `.set` beside it**: all that Save writes, by the channels' new names. A computed channel's formula is not written, or
   reopening would make the channel twice. The marks on it, its place in the pairs and on the diagrams, colour, limits
   and lane height go on as those of a channel of the record.
5. **A computed channel with a complex value** (an impedance on the circle diagram). Its samples alone lose the angle, and the
   diagram would draw a wrong curve. Its formula goes into the `.set` under a key of its own beside the channel (not the list
   of computed channels). On opening, the channel is one channel of the record, its samples from the file, and the diagrams take its
   complex value from the formula. When the formula cannot be evaluated, or gives other samples than the file's, the
   channel is left out of the diagrams that need the angle rather than drawn wrong.
6. **Diagrams**: the settings of a diagram that is closed or shows nothing are not written.
7. **After it** the tab holds the new record, as if it had been opened from the file, with the same view (zoom, visors, panes).
   Undo starts anew when channels were made or merged by the save; without any (nothing computed or pasted) it stays as today.
8. The originals are never written unless the user chooses them in the dialog and answers its question. The proposed name
   differs from the original's when the new record differs from it (`rec_merged` today; one rule for both).
9. **The archive** (`.zip`) holds the record in the same form as today; it is not part of this. (0.12.0: it holds the record as
   it is shown, [below](#the-archive-649-0120).)

## Texts

«Зберегти» (tooltip: what it writes), «Зберегти як…» (tooltip: a new oscillogram with the computed and pasted channels),
«Завантажити набір параметрів…», in both languages; the ribbon's button is Save. The dialog's title: «Зберегти осцилограму як».
Shortcuts stay.

## Not goals

A choice to write values as they are shown; `.set` files under another name; loading a set's marks into another record.

## Verification

Round trips for ASCII, BINARY, BINARY32, FLOAT32 and `.cff`: own channels byte for byte the same in the `.dat` when no channel is
added, value for value when some are; every flag; computed real and complex, digital computed if there are any; pasted at a lower, the
same and a higher rate; names that collide; a formula over a renamed, a hidden and an inverted channel; the circle before and
after. An older CASTOR opens the new files (the new key is ignored). A clone run with the real dialogs.

## The builder's questions

The builder read this design against the code on 2026-12-30. The answers are the controller's unless marked; where one differs
from the text above, the answer holds.

**Agreed by the maintainer** (2026-12-30): the box when Save meets pasted or merged channels; a pasted channel with a higher
rate raises the record's; undo starts anew after a Save As that made channels.

**The maintainer's last answers** (2026-12-30):

- **Complex computed channels: the user chooses at the save** («давай дамо вибір на такий випадок»). When the record has such channels
  (answer 9 says which), Save As asks after the file is chosen, naming them: «Один канал» (default: the curve in the file, the
  formula in the `.set`, as in Save As 5), «Два канали» or «Скасувати». One answer for all of them. Two channels: the real and the
  imaginary part, named by the channel with «R» / «X» for ohms, «P» / «Q» for power, «Re» / «Im» for the rest; ohms become an
  R/X pair of the circle diagram. The box says in a sentence each what is lost: with one channel other programs and a file without its
  `.set` have no circle diagram; with two the curve of the channel itself is not in the file.
- **Ctrl+S is Save, Ctrl+Shift+S is Save As.**
- **Samples with decimals of an ASCII file are written as they were** ([#571](https://github.com/dmytrobsp/fastview-rea/issues/571)):
  the record's own channels keep their decimals; a file that came with whole numbers stays with whole numbers.
- **The merge's faults** ([#576](https://github.com/dmytrobsp/fastview-rea/issues/576),
  [#577](https://github.com/dmytrobsp/fastview-rea/issues/577), [#578](https://github.com/dmytrobsp/fastview-rea/issues/578)) are fixed in
  0.11.0 (unit merge-time), in the function that «Об'єднати» and Save As share.

1. A pasted record that begins before the own one or ends after it: the record is made longer, as «Об'єднати» does. The own
   samples stay; the added time is stored as 0, as it is shown (a missing
   mark would come back as the last value held flat); the start time moves with the first sample.
2. «Лише параметри» in the question at closing: the close goes on.
3. The settings of a closed or empty diagram are left out of the file and stay in the tab. Open: its pane is shown, also behind
   another tab, hidden at the edge or outside. Empty: no channel and no pair drawn. A channel's own marks "on the vector /
   circle / frequency diagram" belong to the channel and are always written.
4. The proposed name is `rec_new` (`rec_new_2`, …) whenever the new record differs from the original; it replaces `rec_merged`.
5. The typed comment is in the `.set`. Save never writes the `.hdr`: a paste's summary of two records must not replace the
   original's comment. Save As writes the new record's `.hdr`: the record's comment, else the summary.
6. The own channels are the same value for value; byte for byte only for files CASTOR wrote.
7. A renamed channel ([#579](https://github.com/dmytrobsp/fastview-rea/issues/579)): in a new oscillogram its new name goes
   into the `.cfg`, for other programs should see the name the user gave, and everything in the `.set` that names it follows. The
   builder's other way (the old name in the file, the new one as an alias) stays right for Save.
8. After Save As the new file is the document's original.
9. The complex key is written only when the channel's complex series differs from the phasor of its samples by more than rounding.
   It is evaluated once, at opening, on the new record, and kept with the channel; the vector diagram and other formulas read the
   same series.
10. «Лише параметри» after a merge: every merged channel keeps its origin; marks go onto the original's samples by time, those outside
    it are left out; no rate and no frequency vectors of the merged grid; formulas over a foreign channel are left out.
11. Limits and level marks of a computed channel are converted when its unit has a prefix. Scale: ±32767 for BINARY, the whole range
    of BINARY32, `a` = 1 for FLOAT32, ±99998 for ASCII; a constant channel has `a` = 1 and `b` = its value.
12. A name made unique changes everywhere it is used, in one pass, the one «Канали» uses.
13. The tab really reads the written file back, and the view is carried over (zoom, visors, panes, tab group, colour). When the
    reading fails the old document stays, with an error. The question before a large record is not asked again.
14. The `.set` and `.hdr` are written together with the record, all or none.
15. A paste marks the document modified.
16. Gaps of the `.set` to close: primary / secondary values, the channel of the frequency correction, the visors, the lanes
    combined into one. The scroll position, a second diagram's options, print ticks and the tab's colour are the window's.
17. A file that is open in another tab is not saved onto ([#573](https://github.com/dmytrobsp/fastview-rea/issues/573), 0.12): a
    message names the tab, nothing is written, and the file dialog opens again. A `.cfg` and its `.dat` are one file here, by any
    spelling of the path, a share of this PC or a network drive for it included. The dialog has what was typed, as after «Ні» to
    the question about replacing. A network that does not answer is waited for two seconds, then the path counts as it is
    spelled; for half a minute it is not asked again. The document's own file is saved onto as before.
18. An automatic colour is that of the channel's name as shown, from the rename on
    ([#609](https://github.com/dmytrobsp/fastview-rea/issues/609), 0.12): the tab, the new file and the record opened again have the
    same one, and it stays automatic. A given colour stays given.

### Save As: the standard and the data format (#624, the maintainer, 2026-12-31)

Every «Зберегти як…» opens one window before the system's file dialog: «Стандарт» (1991, 1999, 2013), «Формат даних» (ASCII, BINARY,
BINARY32, FLOAT32), «Файли» (.cfg + .dat or one .cff), «Векторні канали» (one channel or two; only when there are channels with a
magnitude and an angle whose angle is used: an impedance, a power, another product or quotient of channels, one on a vector or a
circle diagram; a plain sum like `Ua+1` is saved as one channel without a question, #602), and notes on what the present choice cannot keep. It takes the place of the question about one or two
channels. What does not exist in a standard is off with a tip, and so is a type whose file could not say the times of the samples;
another standard moves such a choice to BINARY and .cfg + .dat. It starts with the record's own type; when impedances do not fit
into that, with 2013 and FLOAT32, and says why. A new name is proposed for a file of another type.

A channel keeps its scale and numbers while the new type can have them, else it gets a scale made for it. The document is the new
record afterwards, opened from its file: its undo history ends with a save in another type, as with computed channels. The rules are in
[comtrade.md](../comtrade.md#another-standard-or-data-format).

### A save of a long record (#596, 0.12.0)

A record of more than a million values (samples times channels, the discrete ones too) is saved on a thread of its own, and so is what «Далі…» has to
find out for it. The small window of the loading stands there meanwhile: the bar and «Скасувати» (Esc).

- **The record cannot change under the save.** It works on a copy of the document, made when it begins. The copy takes next to no
  memory: a record's samples are shared by its copies until one of them is changed (`fvb_core::Series`), and then only that
  one changes. What the save makes is put into the document at the end, on the window's thread.
- **Meanwhile** the window is drawn, moved and resized, and another record may finish opening; commands, clicks and keys wait, as
  with every window of a question. Files that are dropped on the window or handed over by a second start wait too, and are opened in
  their order when the save is over, cancelled or failed ones too: the record that is being written is the saved one's tab then.
- **A cancel** counts until the new files begin to take their places: the document, the folder and the files there are as
  before. From then on «Скасувати» is off; the rest is reading the new record back.
- **A failure** says why in a box. Nothing is in place then, and the document is as it was; but for a new record that cannot be read
  back: its files are there, and the old document stays.
- **Closing the program** waits: it closes when the record is saved. When the save fails or is cancelled it stays open.

The samples go to the disk piece by piece, without a copy of the whole file in memory. A short record is saved at once, as before.

## A record's comment is its own (#595, #541, 0.12.0)

The `.hdr` goes by the file's name only, so a record could show the comment of another one: a new `.cfg` beside a `.hdr`
left from a record that is gone (#595), and a `.cff` without a comment beside a `.cfg` saved later with the same name (#541).
One rule for both: **a record that CASTOR writes says its own comment, an empty one too, and a `.hdr` beside a `.cfg` is that
`.cfg`'s.** So a `.cff` always has an HDR section; a `.cfg` without a comment empties a `.hdr` that is there, after the
question Save As asks before it replaces one (nothing is deleted, none is created where none was); and a `.cff` without an
HDR section, which Save does not rewrite, reads the `.hdr` only when no `.cfg` of its name is there. Other programs' records
(`.cfg` with `.hdr`, `.cff` with or without HDR) read as before, but for that last case with all three files of one name.

There it hides a comment that may be the `.cff`'s own: another program's `rec.cff` without HDR keeps it in `rec.hdr`, and a
`rec.cfg` saved beside it with the same comment or with none leaves that text in place, but the `.cff` no longer shows it.
Nothing in the files tells whose the `.hdr` is (the comment as it was, or a paste's summary), so showing it would bring
#541 back.

Save As asks before it empties or replaces a `.hdr`, beside a record file that is there too: the system's own question
names the record file only. It does not ask for the comment the record came with, nor when the record file is not written.
The rules are in [comtrade.md](../comtrade.md#a-records-comment-is-its-own).

## The settings of `rec.cfg` and `rec.cff` are their own (#650, 0.12.0)

The `.set` went by the file's name only too, so each of the two opened with what the other had saved: the settings, the
comment, the code page (and names read in the wrong one). The rule: **a `.set` says which of the two it was saved for, and the
other one does not use it but has a file of its own, `rec.cfg.set` or `rec.cff.set`.** A `.set` without the note is for both; the
first of the two that is saved then leaves it to the other. Nothing is asked, as nothing is replaced: a Save As of `rec.cff` as
`rec.cfg` leaves the settings of `rec.cff` alone. Save As asks still about a file left from a record that is gone.

Considered: one file with a question before the other record's settings are replaced (one of the two always loses them);
one file with the settings of both (an older version would read, and write, the wrong half).

## The archive (#649, 0.12.0)

> так, додай .set і коментар до архіву у 0.12

The archive holds the record as it is shown, so that what is unpacked on another computer looks as in the tab: the record's own
files with what Save would write at that moment, or, after a paste, a merge or a deletion, the new record as Save As would write
it in the record's own type, its computed channels staying formulas. The disk and the document stay as they are. The window of
Save As is not shown; what its notes would say comes in one box after the archive is written. The rules are in
[comtrade.md](../comtrade.md#the-archive-архів-осцилограми-zip).
