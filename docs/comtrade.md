# COMTRADE in CASTOR

How CASTOR reads and writes COMTRADE records, revision by revision. The rules follow IEEE C37.111-1999 and
IEEE C37.111-2013 / IEC 60255-24:2013; where a revision has no such rule (1991), CASTOR keeps its earlier reading.
The code is `crates/fvb-core/src/comtrade.rs` (the record, its rules, time stamps and rates) and the files of
`src/comtrade/`: `cfg.rs` and `dat.rs` read, `write.rs` writes, `cff.rs` is the single-file container, `encoding.rs`
the text encodings. `Rules::of(rev_year)` holds one switch per rule, so moving a rule to another revision changes one
line. The tests are `crates/fvb-core/tests/comtrade_2013_rules.rs` (one synthetic record per rule), `comtrade_2013.rs`,
`formats.rs` and `record_header.rs`.

## The revision

The third field of the `.cfg`'s first line (`station_name,rec_dev_id,rev_year`) is the revision. If it is missing
or does not parse, the record is read as 1991. Revisions 2001 to 2012 read as 1999, and 2013 and later as 2013.

| Rule | 1991 | 1999 | 2013 |
|---|---|---|---|
| Missing-data markers | no | yes | yes |
| Time axis from the rate sections, `timemult` on the stamps only | binary data, `timemult` on the rates too | yes | yes |
| Dates day / month / year | no (month first) | yes | yes |
| ASCII data: a row is one line, an empty field is missing | no | no | yes |
| Binary sample numbers from any start | no | no | yes |
| `timemult`, `time_code,local_code`, `tmq_code,leapsec` by position | no | no | yes |
| Data-file time stamps in ns when the `.cfg` start stamp has more than six fractional digits | no | no | yes |

## The `.cfg`

- **Line 2**, `TT,##A,##D`. The letters A and D may be in either case. A record may have digital channels only
  (`##A` = 0): it opens with its digital lanes, and has no analog lane, no analysis window and no frequency
  estimate. A record with no channel at all, or no samples, is refused with "invalid file format".
- **Analog lines**, `An,ch_id,ph,ccbm,uu,a,b,skew,min,max,primary,secondary,PS`. A numeric field is read by its
  leading number, so exponent notation works (`5E-1`). PS (`P` or `S`) may be in either case. A 1991 line has
  only the first ten fields; primary and secondary then default to 1 and PS to S. A sample's value is
  `a · x + b` in the line's unit, `x` being the number in the data file. CASTOR keeps values in the unit without its SI
  prefix, so for a channel in kV it is `(a · x + b) · 1000` V: the prefix goes with the offset as with the scale. ADC
  counts and the writer go the same way back. `min` and `max` are not used when reading.
  `skew` is counted in the angles and written back as it is ([below](#the-skew-of-a-channel)).
- **Digital lines**, `Dn,ch_id,ph,ccbm,y` (1991: `Dn,ch_id,y`). The normal state `y` is kept and written back.
- **`lf`**, the line frequency. It may be 0 (a DC or simulated record). The record's integer rate is then its
  sample rate itself, the nominal frequency track is 0 throughout (never NaN), and the analysis window has the
  default length of 20 samples. (In general, a rate below half the line frequency gives a nominal track equal to the
  line frequency rather than an infinite value.)
- **`nrates`**, then a `samp,endsamp` line per rate. `endsamp` is the number of the section's last sample, counted
  from 1. With `nrates = 0` one `0,endsamp` line follows, and the time-stamp column is the time axis.
- **The two time stamps** (first sample, trigger) are `date,time`, kept as written. From 1999 the date is
  dd/mm/yyyy; in 1991 it is mm/dd/yy. If the second field is above 12 the two are swapped, so a date written the
  other way round still reads. A two-digit year is one of 1970 to 2069 (`98` is 1998, `24` is 2024). The time is `hh:mm:ss.ffffff` and may have any
  number of fractional digits (2013 allows nanoseconds). Both fields may be empty.
- **The data-file type**: `ASCII`, `BINARY`, `BINARY32` or `FLOAT32`, in any letter case. Any other type is
  refused with "invalid file format". The line is written back as read.
- **`timemult`** (from 1999) multiplies the time-stamp column only.
- **`time_code,local_code`** (2013): the time zone of the record's stamps, and the time zone of the recording
  site. Each is written `0`, or a sign and hours with an optional `h` and minutes (`+5`, `-5h30`). `x` or an empty
  field means unknown. The record parameters show the stamps in UTC (the stamp less `time_code`; an unknown
  `time_code` counts as UTC) or in the site's local time (UTC plus `local_code`; an unknown `local_code` leaves
  the stamp in its own zone). With neither code the stamp is shown as written.
- **`tmq_code,leapsec`** (2013): the clock's time quality and the leap-second indicator. They are kept, written back and shown
  as text in «Параметри файлу», each where the file has it ([#468](https://github.com/dmytrobsp/fastview-rea/issues/468)); no value
  depends on them. The time quality is the indicator of IEEE C37.118, a hexadecimal digit: `0` the clock is locked to its source,
  `1` to `B` it is not and its time is within 10⁻⁹ s, 10⁻⁸ s … 10 s of UTC, ten times more with each, `F` the clock has failed
  and the time is not reliable. The leap second: `0` none, `1` one added in the record, `2` one deleted, `3` the time source
  cannot say. Another code is shown as it is.
- At 2013 the lines after the data-file type are read by position. An empty `timemult` line reads as 1, and an
  empty time-code line keeps the time-quality line in its place.

### The skew of a channel

A recorder with one converter takes the samples of a row one after another: each channel has its `skew`, how many µs after the
start of the sample period, the time of the row, its samples were taken. Up to 0.11 it was kept only, and at 50 Hz the angle
between two channels 200 µs apart was 3.6° off. Now it is counted ([#467](https://github.com/dmytrobsp/fastview-rea/issues/467)):

- **The phasor** of a channel is that of its samples turned back by 2π · f · skew, `f` being the network frequency, and under the
  frequency correction the measured one at that sample; in a record that names no network frequency, that of the window. So it is
  the phasor at the time of the row, and the angles between channels are right wherever one is read: the vector, the circle and
  the differential diagram, the quick analysis, `arg:`, impedances, powers, symmetrical components and every other formula over
  phasors.
- **What has no angle stays**: the samples, RMS, the size of a harmonic, the mean, `fault:`, the numbers at the visor, the CSV.
- **The curve** is drawn at the times the samples were taken, where that is half a pixel or more at the zoom; the numbers at the
  visor are those of the row all the same. So is a pasted channel's.
- **«Параметри файлу»** says the skews, from the least to the largest, where a channel has one, and which do not count.
- **An instantaneous formula** (`Ua-Ub`) is over the samples of a row as they are, and its curve stands at the time of the row:
  where its channels have other skews its samples, and the RMS over them, are of moments that much apart. Its phasor is worked
  out from the phasors, and is right.
- **A skew that all channels of the file have** says nothing of the angles between them: it is not counted, and not one bit is
  other than without it. Nor is one longer than both a sample period and a period of the network: it is no skew but a damaged number.
- **A merge** puts the rows of the records together, and each channel keeps its skew beside them, one that is resampled too: its
  values are then of moments that much after the grid's times. So a sample that falls on a time of the grid is there as it was. A
  copied channel takes its skew along; the merge bar counts it.
- **A new record** has the skews of its own channels. A formula channel that is a wave over channels of one skew gets that one; over
  several, its formula goes into the `.set` for the angle, and it stays one channel. Without the
  `.set` its angle is that of its samples.
- **A file of 0.11**: each channel with an angle of its own (an impedance, a power) opens with it. Where its curve is the same with
  the skew and without, as an impedance's is, the angle is the right one, else the one that 0.11 gave.

## The data file

### ASCII

Each row is `n,timestamp,A1…Ak,D1…Dm`. Numbers may be written in exponent notation; a number past the range of
a double (`1e400`) is a missing value at every revision. At 2013 a row is one line, and fields missing at the end of
a short row are missing values; a line without its stamp is no row, and a file whose rows would hold more than
four samples per byte of the data (only short rows can: a full row takes two bytes a field) is refused with
"invalid file format" rather than cut short. Up to 1999 the fields are taken in order wherever the line ends fall.
A blank line, or a trailing ^Z, is not a row.

### Binary

All numbers are little-endian. Each record is:

| Field | BINARY | BINARY32 | FLOAT32 |
|---|---|---|---|
| sample number | uint32 | uint32 | uint32 |
| time stamp | uint32 | uint32 | uint32 |
| each analog value | int16 | int32 | IEEE 754 float32 |
| digital channels | 16 per uint16 word, the first channel in bit 0 | same | same |

The record size follows from the channel counts. At 2013 the sample numbers may start anywhere. If they do not run
on at the standard size but do at a size an older writer used, that size is taken. There are two such sizes:
4-byte values under `BINARY` (older builds of CASTOR wrote revision-2013 records so), and a digital part packed into
bytes; under `BINARY32`, 2-byte values (older builds wrote those at revisions other than 2013). Up to 1999 the
sample numbers of the first records must read 1, 2, 3, 4, and the digital part falls back to bytes when they do
not. A `BINARY32` record numbered otherwise is refused, except at 1999 when it is numbered at 2-byte values (older
builds wrote 1999 `BINARY32` records so).

### Missing data (from 1999)

Each channel keeps which of its samples are missing, and a save writes the revision's marker back for them, so a record
saved and read again has the same missing samples (an ASCII one as `99999`, the marker the 1999 and 2013 revisions give
ASCII data; an empty field reads as missing too). In memory a missing sample holds the channel's previous value, and a
missing first sample the value of 0, `b`, so that every sum goes on over ordinary numbers; what is shown says that there
is none ([below](#what-is-shown-of-missing-data)). A merge («Об’єднати») keeps the marks, and a copied channel takes them
along. The time a merged record has before or after a channel's own record is no missing data: the channel is 0 there, in
the file too. The markers are:

| Type | Missing sample |
|---|---|
| ASCII | `99999`, or an empty field |
| BINARY | −32768 (0x8000) |
| BINARY32 | −2147483648 (0x80000000) |
| FLOAT32 | the most negative float (−3.4028235·10³⁸, 0xFF7FFFFF); NaN and ±inf: at every revision |
| binary time stamp | 0xFFFFFFFF; the sample takes the previous sample's time |
| ASCII time stamp | an empty field; the same |

Revision 1991 has no markers: there −32768 is an ordinary value.

### What is shown of missing data

Up to 0.11 a missing sample was shown, and counted with, as the value it holds: a long stretch without data looked like a
steady signal. Now there is no value ([#587](https://github.com/dmytrobsp/fastview-rea/issues/587)):

- **The curve** has a gap over missing samples, on paper too; samples between two gaps that fall on one pixel, or one alone,
  are a dot at any scale. Min, Max, the lane's range and the range that the limits' window begins with are those of the
  samples there are.
- **What is worked out over a window** (RMS, a harmonic, the mean, a phasor) has no value while the window holds a missing
  sample, one is enough: a period, several in the frequency diagram, three for `Fault:`; under the frequency correction the
  samples that count in the integral, up to two more than a whole period has. Before the first whole window it is 0, as in
  any channel.
- **A formula** has no value where one of its channels has none, each part by what it reads: `Ua+Ub` at the missing sample,
  `Mod: (Ua)` for a period. Its channel has a gap there, and so has what is worked out from that channel.
- «—» stands for no value in the lane headers and in the diagrams' tables. The vector diagram has no arrow; none at all when
  the channel that the angles are counted from has no value, for they are not known: it stays chosen, and the circle says so.
  A path is broken, with a dot for a part of it on one pixel. The frequency diagram has no bars. In a CSV the field is empty.
- **«Видалити постійну складову»** takes off the mean of the whole periods in which no sample is missing; where there is none, of
  the samples there are.
- **The frequency channel** of the correction may lack samples too. The network frequency counts there, as where the channel
  reads 0: the values are those of whole nominal periods, and none of them is lost for it.
- **The merge bar** does not synchronise by a place where either channel lacks samples, and says so.

### The time axis

From 1999, with at least one rate section and every `samp` above 0, the times come from the rate sections. The first sample is
at 0, and each later one is 1 / samp after the one before it, at the rate of the section it belongs to. Samples
past the last `endsamp` go on at the last rate. `timemult` does not apply here. Otherwise (`nrates = 0`, or a
`samp` of 0) the time is the stamp × `timemult`, with stamps read as unsigned 32-bit numbers. The stamp's unit is
the microsecond, except at 2013 when the `.cfg`'s start stamp (the trigger stamp when the start is empty) has more
than six fractional digits: the record then has nanosecond resolution and the stamps count nanoseconds. Rate times
are rounded to whole microseconds, stamp times to whole units of the stamp.

The sample count comes from the data file, not from the `.cfg`: an `endsamp` beyond the data reserves no memory
for samples that are not there, and a channel count beyond the `.cfg`'s lines is refused.

In 1991 an ASCII row's time is its stamp × the multiplier, whatever the rates say. A binary record's time comes from the
rate sections as from 1999 on, × the multiplier (a file of that revision has none by the standard, and then it is 1): 500
samples at 1000 Hz end at 0.499 s whatever the line frequency is. Without a rate section, or with a `samp` of 0, it is the
stamp × the multiplier. Up to 0.11 such a record was timed by the integer rate below, and so a little short or long
([#659](https://github.com/dmytrobsp/fastview-rea/issues/659)); one rate that is a multiple of the line frequency gives
the same times as then. What a `.set` keeps of the time axis (marks, visors, the scale) is kept by samples and
stays on them.

A 1991 stamp is a whole number, read in full from ASCII data and as a signed 32-bit one from binary data. Where a
stamp falls by more than 2³¹ from the one before and the next ones go on from there or stay that low, a 32-bit count
(with a sign or without) has run over: 2³² are added to it and all that follow. So a record of any length keeps rising
times, and a negative first stamp (a start before the trigger) stays as it is. A stamp more than 2³¹ off the one before,
which the next ones come back from, is damaged and moves no other. A fall from 2³² or past it is no run-over: such
stamps were written in full, and they are read as they are. A run-over is not always told where pauses of about 10 to
35 minutes come beside it, or within the first three rows, nor a damaged stamp beside one. In a binary record a pause of
2³¹ units (35 minutes) or more between two samples cannot be told. A file of several recordings one after another, each
from a negative start, whose stamps fall back by more than 35 minutes at a joint, is taken as a count run over.

### The integer rate

The record's integer rate R says how many samples the windows of the signal functions have: R / line frequency, a whole
number. It is the rate of the `.cfg` to the nearest multiple of the line frequency (1000 Hz at 60 Hz gives 1020), with
several sections their mean snapped to a standard rate, and without a rate that of the first step of the stamps. With a
line frequency of 0 it is the rate itself, rounded to a whole number (1234.5 Hz gives 1235). It can be typed in «Параметри
файлу»; the times stay.

«Частота для корекції розрахункових значень» makes the windows periods of a measured frequency, which are no whole number
of samples. It counts with the rate of the file itself, not with R, while none was typed
([#658](https://github.com/dmytrobsp/fastview-rea/issues/658)): else a steady wave would read differently by its phase, at
1000 Hz and 60 Hz by 1 % and 4°. Without a rate in the `.cfg` that is the mean rate of even stamps; where these agree with R
to their rounding it is R; it is R, too, where all steps are equal and R is within the rounding of one (a recorder that rounds
its step once, 833 µs for 1200 Hz), and where the steps are uneven. A pasted channel has the rate of its own file, a merged one that of the
record it is in. A record with several rate sections has no such correction: its list is off in «Параметри файлу», with a tip,
and a choice that an older `.set` stored is kept ([#681](https://github.com/dmytrobsp/fastview-rea/issues/681)).

## Writing

- The `.cfg` is written with CR LF line ends. It has the revision as read and the analog, digital, rate and stamp
  lines; from 1999 it also has primary / secondary / PS and `timemult`, and at 2013 the `time_code,local_code` and
  `tmq_code,leapsec` lines as read.
- The rate sections are written only where they give the record's times (to 1 µs). Otherwise — a record timed by
  its stamps — the `.cfg` has `0` / `0,n` and the time stamps carry the times. «Об’єднати» leaves the record's
  times and rate sections, the first and the last one longer by the samples added; in a record timed by its stamps,
  samples are also put into a pause where the pasted channel has some. With a channel of a higher rate it gives the
  record one section of an even grid at that rate. Every number of the `.cfg` — a, b, skew, primary / secondary,
  the line frequency, the rates, `timemult` — is written in full: the shortest text that reads back as the same
  number (a whole number stays whole). A ratio keeps its spelling as read while it still holds; an edited one goes
  out as its value.
- The time stamps are written in the record's unit (µs, or ns for a nanosecond 2013 record) divided by
  `timemult`, ASCII and binary alike (a record without a revision field has no `timemult` line, and its stamps are
  not divided; a `timemult` of 0 is written as 1). From 1999 `timemult` is raised by a whole factor where the last
  stamp would not fit: past 32 bits in binary data (71 minutes in µs, 4.3 s in ns), past the standard's 10 characters
  (9999999999: 2 h 46 min in µs, 10 s in ns) in ASCII data; in a record timed by its stamps the times are then rounded
  to that many units. An ASCII stamp between the two is exact and valid by the standard, but a reader that keeps stamps
  in 32 bits may not read it.
- A record without a revision field (revision 1991 as CASTOR makes one) has no `timemult` line. Its ASCII stamps are
  written in full, so past 35 minutes
  they pass a signed 32-bit number, past 71 an unsigned one and past 2 h 46 min the standard's 10 characters: CASTOR
  reads them, another reader may not. A binary record has the low 32 bits of each stamp.
- The data file has the record's type at every revision: ASCII rows of whole ADC codes, or for a channel whose
  file had samples with decimals (`12.7739`) of those numbers again, with the digits they had; BINARY int16, BINARY32
  int32 and FLOAT32 float values. From 1999 a sample read as missing is written as the type's marker (ASCII
  `99999`), and any other value never lands on a marker: it stops one step short (−32767, −2147483647, the float
  next to the most negative one; an ASCII 99999 is written 99998). FLOAT32 values stay within ±f32::MAX (never
  ±inf). The binary time stamp is then unsigned and stops short of 0xFFFFFFFF.
- Every type at 1999 and 2013 reads back with the same times, the same missing samples and the same values, as
  `.cfg` / `.dat` and as `.cff` — the values as the file type holds them: ADC codes for ASCII, whole ones for BINARY and
  BINARY32 (saturated at the type's range), single precision for FLOAT32.

### A new record («Зберегти як…»)

«Зберегти» writes the parameter set (`.set`) only; «Зберегти як…» makes a record of what the document shows, in the
standard, the data format and the kind of file chosen in its window ([below](#another-standard-or-data-format)):

- The record's own channels keep their stored samples and their `.cfg` fields, whatever is set for them (inversion, no
  DC part, RMS, hidden): those are in the `.set`. A renamed channel has its new name in the `.cfg`; a text the
  code page or a line of the `.cfg` cannot hold is there as near as it can be, and in full in the `.set`. Names that 866
  cannot hold and 1251 can go out in 1251.
- Computed channels follow the analog ones, with a ratio 1 / 1 and their unit without its prefix. Their scale uses 90 % of
  the range of the data-file type (±99998 for ASCII, ±32767, ±(2³¹ − 1); `a` = 1 for FLOAT32), so that the larger values
  of a later merge at a higher rate fit too, with zero on a whole step; a constant channel has `a` = 1 and `b` = its
  value. What is no number is a missing sample, at 1991 a 0 (of an impedance its limit). So is what would be worked out from a
  missing sample; at 1991, where that one is the value before it, it is what the formula gives over that (of an impedance the
  limit).
- An impedance (a computed channel in ohms) goes into a BINARY or an ASCII file up to a limit, for over a dead line it runs
  up to hundreds of thousands of ohms, and a step for these is larger than a fault. The limit is 3 times the largest level
  that lasts (three periods within 20 %) or 300 times the smallest one (a period), whichever is more, with two digits; less
  where the step would pass 6 % of the smallest level, but 1.2 times the lasting one at least; a level that would make the
  step coarser than 10 % of the smallest one and 0.04 Ohm is given up. The magnitude of the complex value counts, for the
  curve and for both parts. What is beyond the limit is a missing sample, at 1991 the limit itself, never 0, in both parts
  whatever the angle is, for one of them alone could pass for a load. Nothing is cut
  where the whole range has a step under 1 % of the smallest level, nor in a BINARY32 or a FLOAT32 file.
- Pasted channels go in as «Об’єднати» puts them; an impedance among them on a scale too coarse for the file as above.
- A vector channel, one with a magnitude and an angle of its own (an impedance, a power), has no angle in a COMTRADE
  file: its formula goes into the `.set`, or the record gets its two parts as channels (R and X, P and Q, Re and Im), as
  the user chooses. The window asks about channels whose angle is used: impedances, powers, other products and quotients
  of channels, by way of another computed channel too, and what is on a vector or a circle diagram; also about one whose
  formula is gone. A plain sum like `Ua+1` is one channel with its formula in the `.set` (#602). Files of 0.11.0 have a
  curve worked out over the values held, and keep its angle there.
- The `.hdr` (the HDR section) has the comment the user typed, else the record's, after a paste the summary of the two.
  A new record says its comment itself, an empty one too ([below](#a-records-comment-is-its-own)).

### Another standard or data format

Every standard (1991, 1999, 2013) and data format can be chosen, from any record. `BINARY32`, `FLOAT32` and `.cff` belong to
2013 (a record of an older revision that has one of the types may be saved in its own again). With the record's own standard
and format nothing here applies, and the file is as before this choice came, but for one thing: a record with no device has
the comma for it in the first line (else the revision would be read as the device), one with no station either in a 1991 file too.

- **The numbers.** A channel keeps `a`, `b`, unit, ratio and skew and its numbers in the data file when the new type can have
  them all: whole ones within ±32767 (`BINARY`), ±(2³¹ − 1) (`BINARY32`), five digits (`ASCII` before 2013; from an ASCII file
  they stay as they are), any number with its decimals (`ASCII` at 2013; an ASCII record's own decimals at every revision).
  `FLOAT32` has the nearest number it holds, about 7 significant digits: whole ones up to 2²⁴ and what came from a `FLOAT32`
  file are exact. Else the channel gets a scale made for it, as a computed one; an impedance then has its limit.
- **Missing samples** stay missing. 1991 has no mark: the value before stands there. For an impedance it is the limit, or a value
  far over its levels, in both parts of a pair, so that it is no load; of one channel it is a missing sample again in a file that has the
  mark, of two channels it stays. So it is before the first value too, in the first period: 0
  would be a fault. The window says so.
- **The angle of a vector channel.** What its formula is over may be rounded in the new file, and the formula then gives not
  quite the curve: how far it is from it, with the number of the farther samples and the farthest one, is kept beside it in the
  `.set`, and another formula is told by that. Where that is over 5 % the channel has no angle, and
  the window says it before.
- **An angle after a merge.** The curve of a vector channel is taken to the new times, and its formula gives something else between
  the samples: they belong together where three quarters of the samples that say something agree, each within 2 % of itself and of
  the middle one. The time without a signal that the merge has added says nothing, and has no angle; nor
  has a sample where the two are more than a quarter apart, for the formula's angle is of another value there. The `.set` keeps the DC part
  that was taken off a channel (`Mean`), for the added time changes the mean. Where the two are too far apart the channel has no
  angle, and the window says it, also for the record's own type (#634).
- **ADC counts** are the numbers of the file: a channel with a scale made for it has others. A formula that was worked out over
  counts keeps its angle: the `.set` has the scale they were counted on (`CountStep`, `CountOffset`, #664).
- **The header.** To 1991: no revision in the first line, dates as month/day/year with two digits of the year (four for a
  year that is not one of 1970 to 2069), no ratios, no `timemult`. To 2013: the time codes are `x,x` (not known), the time quality is `F` (not
  reliable) and the leap second `3` (not known to the source), for an older record says nothing of its clock; both zones unknown
  show the stamp as written. Before 2013 a time of day has at most six digits of the second; the rest is cut. The time zone
  and the quality of a 2013 record go. The day and the time stay the same ones as CASTOR reads them.
- **The names** keep their code page ([below](#text)). At 2013 names that would read there as UTF-8 by chance, also one a
  channel gets in the program, are written in UTF-8; a record
  read as UTF-8 goes into an older revision in the program's code page when that has all its characters, else in UTF-8 with
  a BOM.
- **The times** are written as above, with a `timemult` of 1. A type whose file would not say them, to a microsecond (in a long record a hundredth of a
  step), cannot be chosen, with a paste
  that waits those after its merge: `BINARY` at 1991 without a rate is off past 35
  minutes, where other programs would read negative times (a record that came so may be saved so), and only a nanosecond record of 2013 has steps under a few microseconds.

## `.cff` (2013)

A `.cff` is one file with sections in this order:

```
--- file type: CFG ---
--- file type: INF ---
--- file type: HDR ---
--- file type: DAT ASCII ---          (ASCII data, to the end of the file)
--- file type: DAT BINARY: n ---      (BINARY32, FLOAT32 likewise; n data bytes follow)
```

- **Reading.** Section headers are found in any letter case. A section's text runs from the line after its
  header (CR LF or LF) to the next header. The DAT byte count is the number after the colon. Without a count the
  data runs to the end of the file. The data starts right after the header line's CR LF (or LF) and is read in the
  type the CFG section names. A file an older build of CASTOR wrote (int32 rows under `DAT BINARY: n---` for a
  record whose type line says `ASCII`) still reads.
- **Writing.** Only records of revision 2013 or later can be written as `.cff`: in the window of «Зберегти як…» it can be
  chosen with that standard. CASTOR writes CFG, then the INF section
  that came with the record, the HDR section (empty when there is no comment), then its own SET section (the record's settings), then the DAT section in
  the record's type. A section's text that does not end its line gets a line end, as the next header has a line of its own (#685);
  that of the HDR section is no part of the comment, neither when it is read nor when it is written. An ASCII DAT section is written without a byte count (`--- file type: DAT ASCII ---`).
- **The comment.** A `.cff` without an HDR section takes its comment from the `.hdr` file beside it, but not when a
  `.cfg` of the same name is there: that `.hdr` is the `.cfg`'s. A save onto the `.cff` the record was opened from, when
  it is still that record, does not rewrite it and leaves such a `.hdr` alone.

### A record's comment is its own

A record CASTOR writes never shows the text of another record's `.hdr` (#595, #541; the settings of two records of one name
are [below](#the-settings-of-two-records-of-one-name)):

- a `.cff` has an HDR section in any case, empty when there is no comment, so it reads no `.hdr`;
- a `.cfg` written without a comment beside a `.hdr` that has text empties that file. «Зберегти як…» asks before it
  empties or replaces a `.hdr`, also beside a record file that is there already, but not for the comment the record came
  with, nor when the record file is not written. No `.hdr` is made where there was none;
- a `.cff` that is not rewritten (another program's, with no HDR section) takes no `.hdr` that stands beside a `.cfg` of its
  name (above).

### The settings of two records of one name

`rec.cfg` and `rec.cff` in one folder have their settings each (#650): the comment typed and the code page with them.

- A `.set` says in `Oscillogram`, `SavedFor`, which of the two it was saved for, `rec.cfg` or `rec.cff`. The other one neither
  reads nor writes it: its own is `rec.cfg.set` or `rec.cff.set`, made when it is saved. A record reads and writes that file
  whenever it is there, else `rec.set`.
- A `rec.set` that does not say, an older version's, is read by both, and so is one that names a record of another name
  (letter case aside): an older version carries the note into the `.set` of a new record, and a record may have been renamed
  with its files. Where both records are there, both have been renamed, and the note says still whose the settings are, by the
  kind of the file it names (#689). While the other record is there and has no file of its
  own, a save leaves it to that one and writes the record's own file; else it writes `rec.set`.
- The archive search deletes with a record its own settings only, and all of them when both records are chosen.
- CASTOR 0.11 and older read `rec.set` for either record, the note does not hinder them, and do not know the other file.
- A record copied or renamed by hand needs its `rec.cfg.set` or `rec.cff.set` with it, when it has one. The archive has all
  that a record needs in one `rec.set`.
- A record called `a.cfg.cfg` has its settings in `a.cfg.set`, the name of a file of `a.cfg`'s own: these two in one folder
  are not told apart.

### The archive («Архів осцилограми (.zip)»)

The archive has the record as it is shown, saved or not (#649), under the record's own name: the `.cfg` and the `.dat` or the
`.cff`, the `.hdr`, a `.set`, and a `.csv` of the values. Nothing else on the disk is written and the document stays as it
is, modified too.

- A record that is the one in its file goes in with the file's own bytes, whatever program wrote it; the `.set` is what
  «Зберегти» would write then (a renamed channel has its new name there). The comment as it is now is in the `.hdr`, or in the
  HDR section of the `.cff`, the one thing that differs there. A record gone from the disk, or whose file holds another one
  since it was opened, is written from the tab.
- With channels pasted, merged or deleted the archive has what «Зберегти як…» would write in the record's own standard, data
  format and kind of file, but for the computed channels: they stay formulas in the `.set`. One whose formula is gone, as a
  channel it was over has been deleted, is a channel of the record. Nothing is asked; what the files cannot keep (an impedance
  over the type's limit, the angle of a channel without a formula, or whose curve is another one since the merge) is said in one box after the archive is written.
- The archive is a `.zip` whatever name is given for it: one without the ending gets it, and a file there that the dialog has not
  asked about is asked about (#689). So no file of a record is replaced by an archive.
- An archive of 4 GB or more is refused, for the `.zip` format counts no further (#686). One that is there stays until the
  new one is written whole.
- The `.set` has the comment too when it is not plain ASCII, and the code page of a record that is read in KOI8-R, as the
  program that opens it elsewhere would have to guess them.

## Text

The `.cfg` (and a `.cff`'s text) is UTF-8 when it starts with a byte order mark. A BOM-less file of revision 2013
or later is UTF-8 when it is valid UTF-8 with at least one multi-byte character, in any script (CJK too): the
revision prescribes UTF-8. Otherwise — an older revision, or bytes that are not valid UTF-8 (a 1251 file) — the
program's encoding setting decides (Windows-1251 by default, or 866, KOI8-R, UTF-8). A short 866 word can happen to
be valid UTF-8, and at 2013 then reads as UTF-8. A record read as UTF-8 is written back all in UTF-8, with the BOM
it came with.

A new record has its names as they were shown, whatever page «Кодування» showed them in, and is read back with them. Of a
record read in 1251 or 866 they go in the page shown, or in 1251 when that holds more of them; of one read in UTF-8 or
KOI8-R in that encoding again (#683), and «Кодування» says that one afterwards. Two channels whose names only read alike in the
page shown («Фаз» and «Фаза» of 866 in 1251) are told apart in the file: the second is «…_2» there, and shown as before; the
Save As window says so. What KOI8-R has no letter for is in full in
the `.set`. Save keeps the page shown, 1251 of such a record too. (An archive of a record that is read in KOI8-R by the
program's setting alone, and shown in another page, is made as a new record: no other program reads those names from its bytes.)
The texts that are no names (the phase, the circuit, the unit) and the INF section go back in the encoding they
were read in, the program's setting.

Blanks around a station, recorder or channel name go. U+00A0 is one too, but in a file read in 1251 a single one at a
name's end is the byte 0xA0, which is «а» of 866 (#652). The program keeps the byte, and shows the name without it while
the record's page is 1251, with «а» in 866: at the open (the guess, then the `.set`), after «Кодування», a loaded `.set`
and an undo alike. Two or more in a row are blanks. The byte 0xFF is a blank of 866 and «я» of 1251: however many there are, they
stay in the record and are shown in 1251, and not in 866. A new record that would have a name beginning or ending with the byte
0xA0 is written in 1251 when that holds the names.

A channel's key in the `.set` is its name's bytes as read, whatever page shows it (#667). Older versions cut the byte 0xA0
at an end, or had «?» or a look-alike where the page guessed has no such letter: «Uі» of 1251 read as 866; of a record in KOI8-R they had «?» for every sign that is no Russian letter. A `.set` with
such a key is still applied, and what it says of that name (settings, formulas, pairs, marks, not the texts typed) goes to
the channel, unless two channels would fit («Фаза» and «аФаз», both «Фаз» in the older key); of «Фаз» and «Фаза» in
one record, what it says of «Фаз» belongs to «Фаз».

A computed channel's key is the name of its definition. No new one is a name that a channel has in the file, or a copy in
the settings, in any letter case and as it reads in any code page (#674, #692). An older `.set` can have such a pair, with
one section for both, written by the computed channel last (`ShowFlags` has its bit 13). At the open the computed channel
gets the next free name («Ub_2») and what it wrote there: the flags, the colour, the height, the place, the limits. The
record's channel keeps its alias and ratios, whether it shows primary values, its frequency vector and the mark that it has
no angle; the rest of it is lost and is as for a channel without settings. Without the bit all of the section is the record's channel's. The formulas, pairs, marks and diagrams that
say the name mean the channel that was shown by it: the record's when that was not renamed, else the computed one.

A settings load (not an open) gives no channel of the record the name that another one has, in any letter case: it gets the first free
name after that, and the status line says so (#704). The formulas and pairs of the loaded file mean the other one.

### The marks

`Comments/Marks` has the marks of the oscillogram (#352, #353), each a node with its number from 1, in their order:

| Attribute | |
|---|---|
| `Kind` | `Interval`, `Time`, `Level` or `Text` |
| `Channel`, `ChannelTo` | the channels by their keys, as above, never by the names shown; `ChannelNth`, `ChannelToNth` tell channels of one key apart (the second one is 1). The second channel is an interval's |
| `From`, `To` | samples from 0: an interval's two ends, a level's piece; a moment and a text have the first alone |
| `Mode`, `ModeTo` | how the channels were shown when the mark was set (`Instant`, `Rms`, `Harmonic 1`, or `Harmonic n p norm` for any other harmonic: its number, its periods, and 0 in the channel's unit, 1 in percent of the first harmonic, 2 of the RMS value, as in the key `Harmonic` of a channel's section): a mark that stands on the curve, or shows a value, is seen in that mode only |
| `Value`, `Full` | a level in the units of the stored samples, as the limits are, or in percent where `Mode` is; `1`: along the whole lane, without `From` and `To` |
| `View` | an interval: `Horizontal` or `Vertical` |
| `Frame`, `Arrow`, `ArrowAt` | a text's frame, its arrow and the sample that one points to |
| `Line`, `Side`, `TextX`, `TextY` | the line's height in the lane from 0 to 1, when it was moved; the side of the text, its place in pixels at 100 % |
| `LineColor`, `Dashed`, `Opacity` | RRGGBB, 0 or 1, percent |
| `Locked`, `Visible` | |
| `Run1`, `Run2`… | the text in pieces: `Text`, or a live value, `Field`: `Shown`, `Level`, or `Time`, `Instant`, `Rms`, `Harmonic N` of the `Start`, the `End` or their `Diff`; with `Bold`, `Italic`, `Underline`, `Size`, `Color` |

An attribute that is missing or damaged is as in a new mark; a sample past the record's end stands on the last one. A mark of an unknown kind or with an unknown live value, or whose
channel is not there (a formula that fails), is not shown and is written back as it was. So are the attributes of `Marks`
itself and its children whose names are no numbers: a newer version's. «Завантажити набір параметрів» takes none of it from the other file.

The moments, level lines and areas of a version before 0.12 (`Comments/Moments`, `Levels`, `Areas`) are read beside them as marks: a
moment of the first analog lane shown, a level, an interval over the area's first and last lane, each in the mode the channel opens
in, with the live value it showed under its words (a moment with words has these alone). A level on a channel that opens in a harmonic is
one of the first harmonic in the channel's unit: an older version shows any harmonic so, and its level is no number of percents. The next save writes them in the new form; only
an element whose channel is not there stays in its old list. CASTOR 0.11 opens such a file without the marks and keeps them through its own save.

Saved for the record in the file while the document has another one (a parameter set after a merge), a mark goes to the file's nearest
samples; one on a channel that the file has not, or wholly outside its time, is left out.

## The standard

IEEE C37.111-1999 and IEEE C37.111-2013 / IEC 60255-24:2013, "Common format for transient data exchange
(COMTRADE) for power systems". The publishers sell the texts; a preview of the first pages of IEC 60255-24:2013 is
public: <https://cdn.standards.iteh.ai/samples/18630/bd064b107fa141a0b814bf73e8a5c86d/IEC-60255-24-2013.pdf>.

Public sources for two fields that the preview does not reach. The skew: B. Cockerham, J. Town, "Understanding the Limitations of
Replaying Relay-Created COMTRADE Event Files Through Microprocessor-Based Relays", a timing offset in microseconds for each
analog channel, <https://selinc.com/api/download/119832>. Its direction, later than the row: an open reader takes the times of each
analog channel as the sample's time plus the skew, <https://github.com/dparrini/python-comtrade>. The time quality and the leap second: the documentation of an open
reader of COMTRADE 2013, <https://docs.rs/crate/comtrade/0.2.1/source/src/lib.rs>; the same time quality codes in IEEE 1344,
which IEEE C37.118 replaced: <https://en.wikipedia.org/wiki/IEEE_1344>.
