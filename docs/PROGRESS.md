# CASTOR — where things stand

The current state, in short. This page is rewritten when things change, never appended to; keep it near 100 lines.
What happened before is in the milestones' ledgers ([milestones/](milestones/README.md)), the record of the original
([original/](original/README.md)), [history/](history/) and `git log`.

Last rewritten: 2026-12-16 (CASTOR 0.8.0 released; milestone 0.9.0 in flight).

## Latest release

- **v0.8.0**, 2026-12-14: [release page](https://github.com/dmytrobsp/fastview-rea/releases/tag/v0.8.0). Linux x86-64,
  Windows x86-64 and macOS (universal) archives. The program renamed CASTOR (#344); the maintainer's layout and one flat
  light look (#92): an own title bar, a one-row ribbon that scrolls when narrow, record tabs, bold channel names, state
  markers, lanes and the panel resized and lanes reordered with the mouse; Ukrainian and English from language files
  with user languages (#348); the graph, the time axis and the diagrams scaled with the display, and a channel-area
  scale (#155, #354); printing that follows the on-screen choices with a «Print at 100 %» checkbox (#395); the inline
  rename (#393); context menus, renames and drags tied to their record with two tab groups (#399). 13 issues.
- v0.7.3, 2026-12-03: [release page](https://github.com/dmytrobsp/fastview-rea/releases/tag/v0.7.3).
- v0.7.2, 2026-12-01: [release page](https://github.com/dmytrobsp/fastview-rea/releases/tag/v0.7.2).

## Where the reconstruction stands

- The program is called **CASTOR** (COMTRADE Analysis & Synthesis Tool for Oscillogram Records; binary `castor`). The
  original no longer binds (since 0.7.3): work is judged on the maintainer's decisions, sensible behaviour and tests.
- Every engine and the UI layer of the original were read and reconciled: the record runs L1–L9.462
  ([original/](original/README.md)); 91.8 % of the original's own code is in cited functions (`tools/coverage.py`, last
  counted for 0.7.0).
- Deliberate improvements: [IMPROVEMENTS.md](IMPROVEMENTS.md); differences the maintainer accepted:
  [ACCEPTED-DIFFERENCES.md](ACCEPTED-DIFFERENCES.md).
- Windows VMs for runs of the original and ours: the testbox clones (`tools/vm/clone.sh`) on a Linux host, local
  Hyper-V clones (`tools/vm/hyperv.ps1`, with a GPU-P option) on a Windows host
  ([agents/windows-testing.md](agents/windows-testing.md)).

## In flight

- **Milestone 0.9.0** ([plan and ledger](milestones/0.9.0.md), branch `milestone/0.9.0`): the maintainer's requests after
  0.8.0 and #156. Done on the branch: the horizontal visors and level lines on computed channels (#405), the flat record
  tab strip and no frame round the channel area (#406, #407), the name up to its value and the discrete bar in the
  curve colour (#408, #409), the edge strip fitted to its buttons (#418), several diagrams of one type with their own
  settings, and diagram windows outside the main window on Windows ([design](design/2026-12-14-floating-diagrams.md),
  #156). Left before the merge: the final review, the maintainer's look on real monitors (vsync with windows outside,
  mixed display scales, an Intel GPU), then the merge and the release, by the maintainer's word.
- The repository rename to `castor` is the owner's action (our account has no admin right); the old-name links that
  remain after it are #388.

## Next topics

- **Layout follow-ups (filed during 0.8.0):** the functions behind the disabled ribbon buttons — the DFT window (#349),
  the visible range (#350), binding the horizontal visors (#351), the text mark (#352), the interval and time marks (#353,
  needs the maintainer's description), synchronisation (#355), the relay-protection analysis window (#356); the
  extra time axis (#357) and the File menu's new content (#359), both needing the maintainer's drawing; reworking the
  rectangle zoom, the reset size and the level line (#358); keytips for the ribbon's buttons (#360).
- **Small follow-ups:** language files that let translators reorder the parts of composed messages (#375); fitting the
  channel header's stat labels to the real name column (#371); printing diagram pages independently of the display scale
  (#370); whole-pixel line widths at fractional scaling off Windows (#383); undo for lane heights, lane order and the
  panel width (#394); undo / redo bringing back a level or area comment dropped with its channel (#414); a sign of the hidden
  buttons of a windowed edge strip (#420); a drag left waiting when a tab is switched by a right-click mid-drag (#396); the scroll bar's
  context menu following the group, not the document (#401).
- **Then, in the maintainer's order:** what #156 left: panes other than the diagrams as real windows, diagram
  windows outside the main window on Linux and macOS (0.9.0 did the diagrams, on Windows only), and the menu cases of
  #209, #211 and #290 that were folded into it (check each against 0.9.0 first); anti-aliased waveforms keeping every sample exact
  (#89).
- **Also in `later`:** the coefficients grid's Ctrl+A / Delete / copy-paste (#286), the finder's shell namespace and
  icons (#39).
- The Hyper-V base's evaluation expires about 2027-02-24: rebuild it with `tools/vm/hyperv-base.ps1` before then.

## Where things live

| What | Where |
|---|---|
| Agent instructions, hard rules | [AGENTS.md](../AGENTS.md) (start here); `CLAUDE.local.md` (main checkout) for this machine |
| The workflow | [agents/workflow.md](agents/workflow.md), reviews [agents/review.md](agents/review.md), Windows runs [agents/windows-testing.md](agents/windows-testing.md) |
| The queue | [GitHub Issues](https://github.com/dmytrobsp/fastview-rea/issues), milestones and labels |
| Milestones, designs | [milestones/](milestones/README.md): plan and ledger per milestone; [design/](design/README.md) |
| What the original does | [original/](original/README.md): L1–L9.x and the specs |
| Deliberate differences | [IMPROVEMENTS.md](IMPROVEMENTS.md) (improvements), [ACCEPTED-DIFFERENCES.md](ACCEPTED-DIFFERENCES.md) (accepted by the maintainer) |
| History | [history/](history/): the completion plan (to 2026-10-30), the ledger's session notes |
| Tools | [tools/README.md](../tools/README.md); `tools/milestone/milestone.py`, `tools/review-package.sh` |

## Keeping this page

- Rewrite it when a release ships, a milestone starts or ends, or the next topics change.
- Short plain lines; links to issues, milestones and the record instead of detail.
- Nothing private: no user data, no machine or account names.
