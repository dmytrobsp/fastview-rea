# CASTOR — where things stand

This page gives the current state in short. Rewrite it when things change; never append to it. Keep it near 100 lines.
What happened before is in the milestones' ledgers ([milestones/](milestones/README.md)) and `git log`.

Last rewritten: 2026-12-29 (milestone 0.11.0 open).

## Latest release

- **v0.10.1**, 2026-12-28: [release page](https://github.com/dmytrobsp/fastview-rea/releases/tag/v0.10.1). Linux
  x86-64, Windows x86-64 and macOS universal archives. The code in order ([ledger](milestones/0.10.1.md)):
  - **Structure**: shared controls and leaf modules point down only, held by a test (#488); the rasteriser and the vector
    walker are the crate `castor-raster` (#489); most of `App`'s fields are in six groups, and the undo names every field
    of a record (#490); the lane view, the planes, the property grid, the merge and the COMTRADE reader are split
    (#492–#495); the window tests stand by area over one test kit (#491). Functions over 200 lines: 6 (13 before).
  - **Checks**: the full gates take about 5 minutes (#485, #486, #514); nextest and sccache were measured and left out
    (#487).
  - **Long records** draw faster: computed channels are not scanned again in every frame (#496).
  - **Undo** gives back a group's members, the channels' file names and the record comment (#517, #519).
  - **The difference band's** arrow and number fit at every scale (#510).
- v0.10.0, 2026-12-23: [release page](https://github.com/dmytrobsp/fastview-rea/releases/tag/v0.10.0).
- v0.9.0, 2026-12-18: [release page](https://github.com/dmytrobsp/fastview-rea/releases/tag/v0.9.0).
- v0.8.0, 2026-12-14: [release page](https://github.com/dmytrobsp/fastview-rea/releases/tag/v0.8.0).

## Where the program stands

- The program is called **CASTOR** (COMTRADE Analysis & Synthesis Tool for Oscillogram Records; binary `castor`).
  It is an independent program: work is judged on the maintainer's decisions, sensible behaviour and tests.
- What CASTOR does not do, or does only in part, is in [KNOWN-LIMITS.md](KNOWN-LIMITS.md).
- Windows runs of ours: the testbox clones (`tools/vm/clone.sh`) on a Linux host, and local Hyper-V clones
  (`tools/vm/hyperv.ps1`, with a GPU-P option) on a Windows host ([agents/windows-testing.md](agents/windows-testing.md)).
- Tests never reach the real settings folder or start a process: all such calls go through one choke point
  (`shell.rs`), and `clippy.toml` bans the direct calls.

## In flight

- **0.11.0** ([ledger](milestones/0.11.0.md)): the four diagram windows in one new style without context menus
  (#530–#532, #482), display limits of channels (#533), an added time axis (#357), Ctrl+A and Ctrl+Shift+A (#534), and
  the bugs left after 0.10.1 (#472, #481, #509, #521, #522, #526, #527), #537 (Save after a merge loses the
  merged channels), #540 (texts in settings files gain a CR with
  every save) #547 and #551 (copied channels lose the
  times past 35 minutes or a million samples); a question before a very large record is opened (#553).

## Next topics

In the maintainer's order: bugs, then improvements of existing functions, then new features.

- **Bugs:** all known ones are in 0.11.0.
- **Improvements of existing functions:**
  - the whole of a very long record in view is still slow to draw (#525);
  - left over from the code order: `popmenu` (#501), the quick-analysis fields (#516), two source checks (#502), gaps of the
    publish guard (#503);
  - apply the analog channels' skew (#467);
  - show the 2013 time quality and the leap-second indicator (#468);
  - soft 1-point chrome lines off Windows at a fractional scale (#474);
  - undo keeps a full copy of the record's samples for every step (#480, needs a design and the maintainer);
  - the rectangle zoom, the reset size and the level line (#358, needs the maintainer);
  - Ctrl+A, Delete and copy / paste in the transformation-ratio cells (#286);
  - anti-aliased waveforms that keep every sample exact (#89).
- **New features:**
  - the functions behind the disabled ribbon buttons:
    - the DFT window (#349);
    - the visible range (#350);
    - binding the horizontal visors (#351);
    - the text mark (#352);
    - the interval and time marks (#353);
    - synchronisation (#355);
    - the relay-protection analysis window (#356);
  - the File menu (#359);
  - ribbon keytips (#360);
  - the finder's shell namespace and icons on Windows (#39);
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
