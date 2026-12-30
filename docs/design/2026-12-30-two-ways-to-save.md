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
9. **The archive** (`.zip`) holds the record in the same form as today; it is not part of this.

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

(to be filled)
