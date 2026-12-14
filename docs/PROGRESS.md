# CASTOR — where things stand

The current state, in short. This page is rewritten when things change, never appended to; keep it near 100 lines.
What happened before is in the milestones' ledgers ([milestones/](milestones/README.md)), the record of the original
([original/](original/README.md)), [history/](history/) and `git log`.

Last rewritten: 2026-12-11 (CASTOR, milestone 0.8.0 in its final stage; latest release v0.7.3).

## Latest release

- **v0.7.3**, 2026-12-03: [release page](https://github.com/dmytrobsp/fastview-rea/releases/tag/v0.7.3). Linux x86-64,
  Windows x86-64 and macOS (universal) archives. Vector printing through the Windows print window (live preview, the
  print-status window with a cancel button), the system page setup, «Сохранить в PDF…» on every platform with a page
  range and paper, anti-aliased previews, Microsoft Print to PDF kept vector; the ОМП feature removed; the About entry
  moved, the parameters bar removed; floating diagrams' drag and resize; mis-encoded channel names; the merge lag.
  14 issues.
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

- **Milestone 0.8.0** ([plan and ledger](milestones/0.8.0.md); branch `milestone/0.8.0`), final stage. It holds:
  - the original's maker, logo, site and the original's name removed everywhere, the program named CASTOR (#344);
  - the new layout the maintainer drew (#92): an own title bar, a one-row ribbon with its own icon set, record tabs, a
    new channel header (state markers for -DC / -1 / RMS, discrete bars, per-lane heights, -A / -D / -C, name and curve
    colours), a status bar with a field per shown visor, one flat light style (the nine «Стиль» looks, the orb and the
    quick-access toolbar are gone; no dark theme, #91 closed), Inter and Roboto Mono;
  - the interface in Ukrainian and English from language files, user languages from a template, the bundled demo record
    and library in both languages (#348); Russian interface text removed;
  - the graph and the diagrams scaled with the display, and the channel-area scale drop-down, ribbon item 35 (#155,
    #354);
  - the print follow-ups #341–#343 and `.gitattributes` (#345).
- Left before the merge: the lane / comment context menu tied to its document with two tab groups (#399, PR #400) and
  the narrow ribbon that scrolls instead of shrinking its big buttons (PR #402), both in review; the maintainer's look at
  the final 165 % window dumps; a new `docs/screenshot.png`; the maintainer's word to merge into `main`; then a release
  (the maintainer's word).
- The repository rename to `castor` is the owner's action (our account has no admin right).

## Next topics

- **Layout follow-ups (filed during 0.8.0):** the functions behind the disabled ribbon buttons — the DFT window (#349),
  the visible range (#350), binding the horizontal visors (#351), the text mark (#352), the interval and time marks (#353,
  needs the maintainer's description), synchronisation (#355), the relay-protection analysis window (#356); the
  extra time axis (#357) and the File menu's new content (#359), both needing the maintainer's drawing; reworking the
  rectangle zoom, the reset size and the level line (#358); keytips for the ribbon's buttons (#360).
- **Small follow-ups:** language files that let translators reorder the parts of composed messages (#375); fitting the
  channel header's stat labels to the real name column (#371); printing diagram pages independently of the display scale
  (#370); whole-pixel line widths at fractional scaling off Windows (#383); undo for lane heights, lane order and the
  panel width (#394); a drag left waiting when a tab is switched by a right-click mid-drag (#396); the scroll bar's
  context menu following the group, not the document (#401).
- **Then, in the maintainer's order:** floating panes and diagrams as real windows (#156, with #209 and #211 folded in;
  size:l, design first; it also carries #290's top-appbar menu case); anti-aliased waveforms keeping every sample exact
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
