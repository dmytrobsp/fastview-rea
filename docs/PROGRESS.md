# CASTOR — where things stand

This page gives the current state in short. Rewrite it when things change; never append to it. Keep it near 100 lines.
What happened before is in the milestones' ledgers ([milestones/](milestones/README.md)) and `git log`.

Last rewritten: 2026-12-24 (CASTOR 0.10.0 released; milestone 0.10.1 in work).

## Latest release

- **v0.10.0**, 2026-12-23: [release page](https://github.com/dmytrobsp/fastview-rea/releases/tag/v0.10.0). Linux
  x86-64, Windows x86-64 and macOS universal archives. CI skips a macOS leg that GitHub gives no runner, and releases
  without it (#444).
  - **CASTOR stands alone** (#446): the documents, the code, the tests and the tools describe CASTOR only. Old
    releases carry neutral notes and `castor-*` archives.
  - **Channel names** (#453, #469): bold, italic and underline, with a name colour. The format is plain by default,
    saved in `.set` and printed. «Канали» has name-colour and curve-colour columns and a «Форматування» toggle that
    remembers its state.
  - **Lane lines** (#454): the lane borders, the panel divider and the other full-width horizontal separators are
    black; the grid stays grey and the zero lines are unchanged.
  - **Each tab group keeps its own** lane height, ruler unit and grid (#464); a panel-width drag in the other group
    no longer changes the active document (#456).
  - **Undo** for lane heights, lane order, the panel width and the document-wide vertical zoom (#394), for a comment
    dropped with its channel (#414), and for «Налаштування з файлу…» as one step; a file with no settings changes
    nothing (#478).
  - **COMTRADE 1999 / 2013** (#465): FLOAT32 and every data-file type in any case, the standard's time axis, missing
    samples held at the previous value, a day-first 1999 date, `.cff` fixes, digital-only records. The rules are in
    [comtrade.md](comtrade.md).
  - **Diagrams**: values tables fit a narrow window (#445); a power-only circle plane zooms (#431); the printout does
    not depend on the display scale (#370); whole-pixel lines off Windows (#383).
  - **Outside diagram windows**: no snap preview at a screen edge (#432); a click on a disabled window brings the
    dialog forward (#433); menus keep to their monitor (#436).
  - **Dialogs** fit a 768-px screen and Tab scrolls to the focused control (#460); language files may reorder the
    parts of a message and reload without a restart (#375, #387).
  - **Tooltips** fit their frame (#473). Small fixes: #386, #396, #401, #420, #438.
  - **Safety**: no test can open a folder, a URL or a process, or write the user's settings folder.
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

- **Milestone 0.10.1 is open** ([ledger](milestones/0.10.1.md), issues #485–#496): code order, which means
  refactoring with no behaviour change, plus faster gates, from the architecture review at the end of 0.10.0. In by
  2026-12-24: the faster publish guard and test profile, the layer of shared widgets, and the splits of the lane
  view, the diagrams, the property grid and the merge. The rasteriser is its own
  crate. The window tests are split by area, the lane view no longer rescans computed channels in every frame, and two
  bugs of the undo are fixed (#517, #519). All units are in and the whole milestone is
  reviewed (5ef3e73b). Waiting for the maintainer's word on the merge and the release.

## Next topics

In the maintainer's order: bugs, then improvements of existing functions, then new features.

- **Bugs:**
  - the finder's and add-formula's tree keeps its own focus, so Tab does not scroll it (#472);
  - a vector diagram's legend is cut off in a narrow pane (#482; the maintainer redesigns the diagram layouts);
  - the deferred minor review findings of 0.10.0 (#481).
- **Improvements of existing functions:**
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
  - the extra time axis (#357);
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
