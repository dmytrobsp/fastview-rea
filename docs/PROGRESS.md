# CASTOR — where things stand

This page gives the current state in short. Rewrite it when things change; never append to it. Keep it near 100 lines.
What happened before is in the milestones' ledgers ([milestones/](milestones/README.md)) and `git log`.

Last rewritten: 2027-01-01 (0.11.0 released).

## Latest release

- **v0.11.0**, 2027-01-01: [release page](https://github.com/dmytrobsp/fastview-rea/releases/tag/v0.11.0). Linux
  x86-64, Windows x86-64 and macOS universal archives ([ledger](milestones/0.11.0.md)):
  - **Diagram windows**: all four in one style with toolbars instead of context menus, the characteristics beside the circle and the
    differential diagram, a self-arranging list of names without values
    ([design](design/2026-12-29-diagram-windows.md)).
  - **Two ways to save**: Save writes the `.set`, Save As makes a new oscillogram with computed and pasted channels as channels
    of their own ([design](design/2026-12-30-two-ways-to-save.md)).
  - **Save As in any standard and format**: a window with the COMTRADE standard, the data format and the files.
  - **Channels**: deleting, duplicating, display limits, an added time axis, Ctrl+A and Ctrl+Shift+A; discrete channels in low grey
    rows that can be dragged among the analog ones.
  - **Merging** keeps the record's own samples and moments and stores the channels' own values.
  - **Reading**: the offset of channels in kV, kA, mV; a question before a very large record.
  - The Windows program starts without the Visual C++ runtime installed.
- v0.10.1, 2026-12-28: [release page](https://github.com/dmytrobsp/fastview-rea/releases/tag/v0.10.1).
- v0.10.0, 2026-12-23: [release page](https://github.com/dmytrobsp/fastview-rea/releases/tag/v0.10.0).
- v0.9.0, 2026-12-18: [release page](https://github.com/dmytrobsp/fastview-rea/releases/tag/v0.9.0).

## Where the program stands

- The program is called **CASTOR** (COMTRADE Analysis & Synthesis Tool for Oscillogram Records; binary `castor`).
  It is an independent program: work is judged on the maintainer's decisions, sensible behaviour and tests.
- What CASTOR does not do, or does only in part, is in [KNOWN-LIMITS.md](KNOWN-LIMITS.md).
- Windows runs of ours: the testbox clones (`tools/vm/clone.sh`) on a Linux host, and local Hyper-V clones
  (`tools/vm/hyperv.ps1`, with a GPU-P option) on a Windows host ([agents/windows-testing.md](agents/windows-testing.md)).
- Tests never reach the real settings folder or start a process: all such calls go through one choke point
  (`shell.rs`), and `clippy.toml` bans the direct calls.

## In flight

**0.12.0** ([ledger](milestones/0.12.0.md)): the bugs and inaccuracies first, then the functions; a test build in between.

## Next topics

In the maintainer's order: bugs, then improvements of existing functions, then new features.

- **0.12, bugs and inaccuracies** (all that are left, but for merging, printing and the copied picture):
  - files: #573, #595, #541, #594, #609, #602, #617, #634, #549, #550, #563; the channels' skew (#467), the time quality (#468);
  - channels and lanes: #601, #603, #580, #607, #556, #546, #636, #620, #638, #640; missing samples as a gap (#587);
  - windows and diagrams: #566, #622, #619, #615, #635, #474; progress of a long opening and saving (#621, #596).
- **0.12, functions**:
  - the channels' window with sections, a button that orders the lanes by it;
  - marks: interval, time with the level line, text (#352, #353); visors that snap to a discrete channel's edges and to peaks (#351);
  - harmonics of a channel (#349), the display limits from the ribbon (#350), a new channel menu, renaming by a double click (#633);
  - a round step of the time scale, an own value of the channel area's scale;
  - the ribbon made small into the title bar, the records' tabs in a new look.
- **0.13, merging and synchronisation**: #355, #554, #583, #588, #592, #597, #604, #608, #610, #637.
- **0.13, printing**: a complete rework (#538), and the copied view as a picture: vector and bitmap together (#581, #641).
- **Later:**
  - speed and memory: formulas (#562), a very long record in view (#525), undo (#480, needs a design);
  - the code: `popmenu` (#501), the quick-analysis fields (#516), two source checks (#502), the publish guard (#503);
  - the transformation-ratio cells (#286), anti-aliased waveforms (#89), keyboard in the trees (#544);
  - the relay-protection analysis window (#356), the File menu (#359), ribbon keytips (#360), the finder's shell namespace (#39);
  - **an own characteristic library system with an editor** (#447);
  - **what #156 left: other panes outside, Linux / macOS, menus past the window** (#439).
- Open questions for the maintainer: delete the branch `m/0.9.0/spike`; the repository description (an admin action);
  the repository rename (#388).
- The Hyper-V base's evaluation expires about 2027-02-24. Rebuild it with `tools/vm/hyperv-base.ps1` before then.

## Where things live

| What | Where |
|---|---|
| Agent instructions, hard rules | [AGENTS.md](../AGENTS.md) (start here); `CLAUDE.local.md` (main checkout) for this machine |
| The workflow | [agents/workflow.md](agents/workflow.md), reviews [agents/review.md](agents/review.md), Windows runs [agents/windows-testing.md](agents/windows-testing.md) |
| The queue | [GitHub Issues](https://github.com/dmytrobsp/fastview-rea/issues), milestones and labels |
| Milestones, designs | [milestones/](milestones/README.md): plan and ledger per milestone; [design/](design/README.md) |
| Known limits | [KNOWN-LIMITS.md](KNOWN-LIMITS.md) |
| Tools | [tools/README.md](../tools/README.md); `tools/milestone/milestone.py`, `tools/review-package.sh` |

## Keeping this page

- Rewrite it when a release ships, a milestone starts or ends, or the next topics change.
- Write short plain lines. Link to issues, milestones and designs instead of giving detail.
- Put nothing private here: no user data, no machine names, no account names.
