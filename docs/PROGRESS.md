# CASTOR — where things stand

This page gives the current state in short. Rewrite it when things change; never append to it. Keep it near 100 lines.
What happened before is in the milestones' ledgers ([milestones/](milestones/README.md)), [history/](history/) and
`git log`.

Last rewritten: 2026-12-18 (CASTOR 0.9.0 released; no milestone open).

## Latest release

- **v0.9.0**, 2026-12-18: [release page](https://github.com/dmytrobsp/fastview-rea/releases/tag/v0.9.0). Linux
  x86-64 and Windows x86-64 archives (no macOS: no runner, #444).
  - **Several diagrams per type** (#156, #426, #434):
    - the buttons add clean diagrams;
    - diagrams are numbered 1…N and are all equal;
    - the record's channel choice belongs to diagram 1;
    - with several diagrams of a type, the channel menu gets a per-diagram submenu.
  - **Diagram windows outside the program on Windows** (#156, #423): full windows with their own taskbar button. You
    drag them out and back, the visor keys work in them, and the title bar is white.
  - **Circle and differential diagrams** (#424): the plot is clipped to the grid, a right-drag zooms exactly to the
    rectangle, a middle-drag pans, and the labels never overlap.
  - **Visor keys** (#425) scroll the view.
  - **The maintainer's fixes for 0.8.0** (#405–#409, #418).
  - 15 issues in all.
- v0.8.0, 2026-12-14: [release page](https://github.com/dmytrobsp/fastview-rea/releases/tag/v0.8.0).
- v0.7.3, 2026-12-03: [release page](https://github.com/dmytrobsp/fastview-rea/releases/tag/v0.7.3).

## Where the program stands

- The program is called **CASTOR** (COMTRADE Analysis & Synthesis Tool for Oscillogram Records; binary `castor`).
  It is an independent program: work is judged on the maintainer's decisions, sensible behaviour and tests.
- Behaviour decisions are in [IMPROVEMENTS.md](IMPROVEMENTS.md) and [ACCEPTED-DIFFERENCES.md](ACCEPTED-DIFFERENCES.md).
  The separation milestone rewrites or replaces both.
- Windows runs of ours: the testbox clones (`tools/vm/clone.sh`) on a Linux host, and local Hyper-V clones
  (`tools/vm/hyperv.ps1`, with a GPU-P option) on a Windows host ([agents/windows-testing.md](agents/windows-testing.md)).

## In flight

- No milestone is open.
- **Next, agreed with the maintainer (2026-12-18): the separation milestone.** It removes everything about the earlier
  program and its maker from the project, from GitHub and from the local machine, after first copying it to one local
  archive folder. README and the repository description then describe CASTOR only. The plan is proposed in chat
  first.
- **Also next: faster gates without losing quality.**
  - Measure each step of `tools/gates.sh`.
  - While a unit is being built, run only its module's tests.
  - Share a compile cache between worktrees, and try cargo-nextest.
  - The full suite stays at each merge and in CI.
- The repository rename to `castor` is the owner's action. The old-name links that remain after it are #388.

## Next topics

- **Follow-ups from 0.9.0:**
  - a power-only circle plane does not zoom (#431);
  - the snap preview shows with an edge marker (#432);
  - a click on a disabled outside window (#433);
  - menus in an outside window use the main window's work area (#436);
  - a shared temp folder in one test (#437);
  - the scale drop-down on a fast double press (#438);
  - what #156 left: other panes outside, Linux / macOS, menus past the window (#439).
- **Layout follow-ups (filed during 0.8.0):**
  - the functions behind the disabled ribbon buttons:
    - the DFT window (#349);
    - the visible range (#350);
    - binding the horizontal visors (#351);
    - the text mark (#352);
    - the interval and time marks (#353);
    - synchronisation (#355);
    - the relay-protection analysis window (#356);
  - the extra time axis (#357);
  - the File menu (#359);
  - the rectangle zoom, the reset size and the level line (#358);
  - ribbon keytips (#360).
- **Small follow-ups:**
  - composed messages in language files (#375);
  - the stat labels' fit (#371);
  - printing diagram pages independently of the display scale (#370);
  - whole-pixel lines off Windows (#383);
  - undo for lane heights, order and the panel width (#394);
  - a drag waiting after a right-click tab switch (#396);
  - the scroll bar's menu (#401);
  - undo of comments (#414);
  - #420.
- **Then:** anti-aliased waveforms that keep every sample exact (#89).
- **Also in `later`:** #286 and #39.
- The Hyper-V base's evaluation expires about 2027-02-24. Rebuild it with `tools/vm/hyperv-base.ps1` before then.

## Where things live

| What | Where |
|---|---|
| Agent instructions, hard rules | [AGENTS.md](../AGENTS.md) (start here); `CLAUDE.local.md` (main checkout) for this machine |
| The workflow | [agents/workflow.md](agents/workflow.md), reviews [agents/review.md](agents/review.md), Windows runs [agents/windows-testing.md](agents/windows-testing.md) |
| The queue | [GitHub Issues](https://github.com/dmytrobsp/fastview-rea/issues), milestones and labels |
| Milestones, designs | [milestones/](milestones/README.md): plan and ledger per milestone; [design/](design/README.md) |
| Behaviour decisions | [IMPROVEMENTS.md](IMPROVEMENTS.md), [ACCEPTED-DIFFERENCES.md](ACCEPTED-DIFFERENCES.md) |
| History | [history/](history/) |
| Tools | [tools/README.md](../tools/README.md); `tools/milestone/milestone.py`, `tools/review-package.sh` |

## Keeping this page

- Rewrite it when a release ships, a milestone starts or ends, or the next topics change.
- Write short plain lines. Link to issues, milestones and the record instead of giving detail.
- Put nothing private here: no user data, no machine names, no account names.
