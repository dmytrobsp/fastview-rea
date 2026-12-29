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
- **COMTRADE: two fields are kept but not used.** A channel's `skew` (every revision) is not applied to its samples
  ([#467](https://github.com/dmytrobsp/fastview-rea/issues/467)), and the 2013 time-quality fields `tmq_code` /
  `leapsec` are not shown ([#468](https://github.com/dmytrobsp/fastview-rea/issues/468)); the rules CASTOR follows are
  in [docs/comtrade.md](comtrade.md).
- **Records up to 10 minutes.** That is the length CASTOR is built and checked for, for now (the maintainer's decision of
  2026-12-29). Longer ones open, but their times can be wrong in ASCII files: a revision 1991 one past 35 minutes
  ([#549](https://github.com/dmytrobsp/fastview-rea/issues/549)), and for other readers any past 71 minutes
  ([#550](https://github.com/dmytrobsp/fastview-rea/issues/550)).
- **No fault location.** CASTOR has no fault-location analysis (the maintainer's decision of 2026-12-02); a `.set`
  file that carries such settings opens normally, and the section is kept unchanged when the file is saved again.
  ([#324](https://github.com/dmytrobsp/fastview-rea/issues/324))

## Formulas

- **Trigonometry of very large angles.** A formula's `sin:` / `cos:` of an angle of 90 112 rad or more, and its
  `tg:` / `ctg:` of 12 800 rad or more, use the platform's own functions instead of the bit-exact port used below
  those bounds (`crates/fvb-core/src/trig.rs`), so such results can differ in the last digits between platforms.
  The signal maths never reaches such angles. ([#116](https://github.com/dmytrobsp/fastview-rea/issues/116),
  [#131](https://github.com/dmytrobsp/fastview-rea/issues/131))

## Windows and panes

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
