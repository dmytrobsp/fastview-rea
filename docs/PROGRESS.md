# FastView-REA — where things stand

The current state, in short. This page is rewritten when things change, never appended to; keep it near 100 lines.
What happened before is in the milestones' ledgers ([milestones/](milestones/README.md)), the record of the original
([original/](original/README.md)), [history/](history/) and `git log`.

Last rewritten: 2026-12-03 (milestone 0.7.3 merged and released as v0.7.3).

## Latest release

- **v0.7.2**, 2026-12-01: [release page](https://github.com/dmytrobsp/fastview-rea/releases/tag/v0.7.2). Linux x86-64,
  Windows x86-64 and macOS (universal) archives. Milestone 0.7.2: every open bug and fidelity gap fixed before the
  rework (72 issues) — the load's single build, the merge bar, non-finite lanes, scroll bars as the system's (look and
  held cadence), plane extents by GDI's rules, the printing status window and per-page jobs, display scaling to 200 %,
  the dialog manager's arrow rules; the eyedropper and the exe's icon added; `.osc` and the help entries removed. Three
  whole-milestone reviews and four rounds of side-by-side runs on Hyper-V clones.
- v0.7.1, 2026-11-26: [release page](https://github.com/dmytrobsp/fastview-rea/releases/tag/v0.7.1).

## Where the reconstruction stands

- Every engine and the UI layer read and reconciled: the record runs L1–L9.462 ([original/](original/README.md)); 91.8 %
  of the program's own code is in cited functions (`tools/coverage.py`, last counted for 0.7.0).
- Deliberate improvements: [IMPROVEMENTS.md](IMPROVEMENTS.md); differences the maintainer accepted:
  [ACCEPTED-DIFFERENCES.md](ACCEPTED-DIFFERENCES.md).
- Windows VMs for side-by-side runs: the testbox clones (`tools/vm/clone.sh`) on a Linux host, local Hyper-V clones
  (`tools/vm/hyperv.ps1`, with a GPU-P option) on a Windows host ([agents/windows-testing.md](agents/windows-testing.md)).

## In flight

- **Milestone 0.7.3** ([ledger](milestones/0.7.3.md)) is merged and released as v0.7.3: vector printing through the
  Windows print window (#263), anti-aliased previews (#334), Microsoft Print to PDF kept vector (#335), «Сохранить в
  PDF…» with a page range and paper (#336), the ОМП feature removed (#324), the About entry moved and the parameters
  bar removed (#318, #319), floating diagrams (#320), mis-encoded names (#321, #325), merge lag and idle frames (#322,
  #323). From 0.7.3 on the original's behaviour no longer binds.

## Next topics

- **Next milestone, to be agreed with the maintainer (design first, `size:l`):** floating panes and diagrams as real
  windows (#156, with #209 and #211 folded in; it also carries #290's top-appbar menu case).
- **Then, in the maintainer's order:** anti-aliased waveforms keeping every sample exact (#89) and scaling the graph
  with the OS (#155); then translations (#88) with the light / dark themes and a simpler modern look (#91 / #92), which
  replace the nine «Стиль» skins (the non-default skins are not matched: #19 / #20).
- **Also in `later`:** the coefficients grid's Ctrl+A / Delete / copy-paste (#286), the
  finder's shell namespace and icons (#39).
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
