# Known limits

What CASTOR does not do, or does only in part, on purpose or for now. Each line names its issue:

- a limit on purpose: the maintainer accepted it, its issue is closed (most with the `accepted` label), and reopening
  the issue reopens the decision;
- a limit for now: CASTOR lives with it today, and the line points to the open issue that would lift it; the line
  goes when that issue is done.

Planned work that lifts no limit listed here (a new feature, an improvement) is an open issue only, not a line here.

## Records

- **`.sto` and `.osc` records are not read or written.** Both are proprietary formats of particular protection
  devices; no sample record is available to build and verify a reader against. Such a file fails to open like any
  unreadable record. ([#49](https://github.com/dmytrobsp/fastview-rea/issues/49),
  [#59](https://github.com/dmytrobsp/fastview-rea/issues/59))
- **No frequency correction in a record of several sampling rates.** «Частота для корекції розрахункових значень» is off for it in
  «Параметри файлу», and a choice that an older `.set` stored does nothing; correcting section by section would be a new function
  ([#681](https://github.com/dmytrobsp/fastview-rea/issues/681)).
- **Channels with different skews** ([#467](https://github.com/dmytrobsp/fastview-rea/issues/467),
  [docs/comtrade.md](comtrade.md#the-skew-of-a-channel)). Angles are right, but a formula over instantaneous values (`Ua-Ub`) takes
  the samples of a row as they are, though they were taken up to a part of a sample period apart: its curve and RMS are a little
  off. Zoomed in, the value at the visor is that of the row's sample, which the curve has a little beside the visor.
- **Records up to 100 million analog values** (samples × analog channels). That is the size CASTOR is built and checked
  for, for now (the maintainer's decision of 2026-12-29): about 4 to 5 GB of memory, a BINARY file of 200 to 300 MB; with
  8 analog channels 12.5 million samples, with 32 about 3 million. Before a larger one is opened the program says how much
  memory it needs and asks; if the memory does not suffice after a "yes", the program ends and unsaved work is lost. Each
  file is counted alone: several large files opened together, or records already open, are not added up. For a large ASCII
  record the size is an estimate ([#563](https://github.com/dmytrobsp/fastview-rea/issues/563)).
- **A merge of more than about 4 GiB is refused**, whatever the computer has: about four and a half million samples with 8
  analog and 16 discrete channels, a million with 32 and 128 ([#527](https://github.com/dmytrobsp/fastview-rea/issues/527)). A computed channel with an angle
  counts as three channels in it.
- **Impedances in a new oscillogram.** Written as one channel, an impedance has its curve in the file and its formula in the `.set`:
  without the `.set`, and in other programs, the circle diagram cannot show it rightly. In a file of
  BINARY or ASCII data an impedance is kept up to a limit that the program finds for each channel, never under 100 Ohm: larger
  values, over a dead line above all, are written as missing, and in a revision 1991 file, which cannot mark that, as the limit.
  Save As offers FLOAT32 for such a record, which keeps them all ([#616](https://github.com/dmytrobsp/fastview-rea/issues/616)).
  Copied into another record such a
  channel has no angle there ([#574](https://github.com/dmytrobsp/fastview-rea/issues/574)).
- **The angle of a vector channel in a merged record** is worked out by its formula at the new times, where the curve is taken from
  the samples. At some samples, where the value changes fast or is hardly more than rounding, it can be another angle than before the
  save; where the formula is more than a quarter off the curve there is none
  ([#710](https://github.com/dmytrobsp/fastview-rea/issues/710)).
- **Save As in another standard or data format** ([#624](https://github.com/dmytrobsp/fastview-rea/issues/624)). FLOAT32 has about 7
  significant digits, so an ASCII sample with more is rounded. Revision 1991 has no transformer ratios, no mark for missing samples
  and no time zone. Where the currents and voltages of a vector channel are rounded by more than about 5 %, its angle is not kept;
  the window says so. A date with two digits of the year is one of 1970 to 2069.
- **Copies of channels in older versions.** CASTOR 0.10.1 and older do not show the copies a `.set` names, and a formula over a copy
  gives their message about a wrong channel name ([#591](https://github.com/dmytrobsp/fastview-rea/issues/591)).
- **Discrete rows among the analog ones in older versions.** CASTOR 0.10.1 and older show the discrete rows below the others
  and, when they save the settings, leave the places of the discrete rows out: opened again in a newer version, the discrete
  rows are below the others too ([#627](https://github.com/dmytrobsp/fastview-rea/issues/627)).
- **Two records of one name in older versions.** CASTOR 0.11 and older open `rec.cfg` and `rec.cff` both with `rec.set` and do
  not know `rec.cfg.set` and `rec.cff.set`, where the second of the two has its settings; what they save into `rec.set` still
  says that it is the first one's. A record they save under the same name in another folder as the other type (`rec.cfg` as
  `rec.cff`) carries that note too, and a newer version opens it without its settings
  ([#650](https://github.com/dmytrobsp/fastview-rea/issues/650)). So does one saved under another name: where `b.cfg` and `b.cff`
  are both in the folder, a newer version goes by the kind of file that the note names, and may take the settings of the one for
  the other's ([#689](https://github.com/dmytrobsp/fastview-rea/issues/689)).
- **Very long records and other readers.** A reader that keeps time stamps in 32 bits may not read an ASCII record past 71
  minutes (4.3 s in nanoseconds): CASTOR raises `timemult` only past the standard's 10 characters. Revision 1991 has no
  `timemult`, and a BINARY record has the low 32 bits of each stamp: without a whole rate CASTOR counts them on, but cannot
  tell a pause of 35 minutes or more, and such a record longer than 35 minutes is not offered in Save As unless it came so.
- **Counting 1991 stamps on past 32 bits** is not always right where pauses of about 10 to 35 minutes come beside the
  run-over, where the run-over is within the first three rows, or where a damaged stamp is beside it or two are side by
  side: the times after it are then off by 4295 s. A file of several recordings one after another, each from a negative
  start, is taken as run over where its stamps fall back by more than 35 minutes.
- **A save cut short can leave a file beside the record.** A record's files are replaced all or none, but if the program
  or the computer stops between the two replacements, the previous samples stay as `<name>.dat.castor-old-XXXXXX`. With no
  new `.cfg` in place, renaming that file back to `<name>.dat` restores the record
  ([#537](https://github.com/dmytrobsp/fastview-rea/issues/537)).
- **The time a merge adds may read back as another value than 0 in a file of whole numbers.** A merged record is 0 before
  and after a channel's own record. A `BINARY` file stores it by the channel's scale and offset (`a`, `b`): where the
  offset puts 0 outside 16 bits, the file holds the nearest value it can; elsewhere 0 is right to half a step of the
  scale. ([#578](https://github.com/dmytrobsp/fastview-rea/issues/578))
- **No fault location.** CASTOR has no fault-location analysis (the maintainer's decision of 2026-12-02); a `.set`
  file that carries such settings opens normally, and the section is kept unchanged when the file is saved again.
  ([#324](https://github.com/dmytrobsp/fastview-rea/issues/324))

## Formulas

- **Trigonometry of very large angles.** A formula's `sin:` / `cos:` of an angle of 90 112 rad or more, and its
  `tg:` / `ctg:` of 12 800 rad or more, use the platform's own functions instead of the bit-exact port used below
  those bounds (`crates/fvb-core/src/trig.rs`), so such results can differ in the last digits between platforms.
  The signal maths never reaches such angles. ([#116](https://github.com/dmytrobsp/fastview-rea/issues/116),
  [#131](https://github.com/dmytrobsp/fastview-rea/issues/131))
- **Percent of a first harmonic that is not there.** Without the frequency correction a window is a period of the nominal
  frequency, so where the network's is another one something of each harmonic is in the others: a channel without a first
  harmonic shows a small one, and the others in large percentages of it. With «Частота для корекції розрахункових значень»
  the window is the measured period; the little that is left of smooth curves is told from a first harmonic and reads «—», but a
  curve with corners or steps (a rectified current, a pulse) can still show such percentages at some samples
  ([#660](https://github.com/dmytrobsp/fastview-rea/issues/660)).

## Windows and panes

- **Ctrl+Shift+A and a small sine on a large DC part.** The key tells instantaneous waves from RMS or harmonic values by
  the samples. A sine smaller than about three tenths of the DC part it stands on counts as a value.
  ([#534](https://github.com/dmytrobsp/fastview-rea/issues/534))
- **An added time axis and pasted channels.** An axis dropped below a pasted discrete channel that is not merged yet
  stands above it. After the merge it can be dragged anywhere.
  ([#357](https://github.com/dmytrobsp/fastview-rea/issues/357))
- **Alt with a dragged visor on some Linux desktops.** Alt held lets a visor stand beside the change or the peak it would
  jump to, but some desktops move the whole window when it is dragged with Alt. Alt pressed after the button goes down, or
  another key for moving windows in the desktop's settings, avoids that; the arrow keys never snap. A horizontal visor is
  free with «Прив'язка візирів» off, a vertical one with no discrete channel selected.
  ([#643](https://github.com/dmytrobsp/fastview-rea/issues/643), [#351](https://github.com/dmytrobsp/fastview-rea/issues/351))
- **A channel drag ends at the window's edge.** Channels cannot be dragged into another program or another CASTOR
  window; Copy / Paste moves them between records. ([#75](https://github.com/dmytrobsp/fastview-rea/issues/75))
- **Diagram windows outside the main window are Windows-only.** On Linux and macOS a diagram floats inside the
  program's window; other panes do not leave the main window yet
  ([#439](https://github.com/dmytrobsp/fastview-rea/issues/439)). An outside diagram on a monitor whose display scale
  differs from the main window's is drawn at the main window's scale and stretched by the system: correct in size,
  slightly soft (the maintainer's decision of 2026-12-14,
  [the design](design/2026-12-14-floating-diagrams.md), decision 22;
  [#156](https://github.com/dmytrobsp/fastview-rea/issues/156)).
- **Windows 10 1507 / 1511 above 100 % display scaling.** CASTOR starts, but draws at one point per device pixel with
  the chrome at its 100 % size. Those releases are long out of support and no such system is available to test on.
  ([#85](https://github.com/dmytrobsp/fastview-rea/issues/85))
- **Printing on Windows before 10 1703.** The system print window is not available there, so Print fails with a
  message; Save as PDF… still works. ([#263](https://github.com/dmytrobsp/fastview-rea/issues/263))
