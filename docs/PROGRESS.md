# FastView-REA — where things stand

The current state, in short. This page is rewritten when things change, never appended to; keep it near 100 lines.
What happened before is in the milestones' ledgers ([milestones/](milestones/README.md)), the record of the original
([original/](original/README.md)), [history/](history/) and `git log`.

Last rewritten: 2026-12-03 (v0.7.3 released; no milestone in flight).

## Latest release

- **v0.7.3**, 2026-12-03: [release page](https://github.com/dmytrobsp/fastview-rea/releases/tag/v0.7.3). Linux x86-64,
  Windows x86-64 and macOS (universal) archives. Vector printing through the Windows print window (live preview, the
  «Диаграмма» switches, our status window with «Отмена»), the system page setup, «Сохранить в PDF…» on every platform
  with a page range and paper, anti-aliased previews, Microsoft Print to PDF kept vector; the ОМП feature removed; the
  About entry moved, the parameters bar removed; floating diagrams' drag and resize; mis-encoded channel names; the
  merge lag. 14 issues.
- v0.7.2, 2026-12-01: [release page](https://github.com/dmytrobsp/fastview-rea/releases/tag/v0.7.2).

## Where the reconstruction stands

- Every engine and the UI layer read and reconciled: the record runs L1–L9.462 ([original/](original/README.md)); 91.8 %
  of the program's own code is in cited functions (`tools/coverage.py`, last counted for 0.7.0).
- Deliberate improvements: [IMPROVEMENTS.md](IMPROVEMENTS.md); differences the maintainer accepted:
  [ACCEPTED-DIFFERENCES.md](ACCEPTED-DIFFERENCES.md).
- Windows VMs for side-by-side runs: the testbox clones (`tools/vm/clone.sh`) on a Linux host, local Hyper-V clones
  (`tools/vm/hyperv.ps1`, with a GPU-P option) on a Windows host ([agents/windows-testing.md](agents/windows-testing.md)).

## In flight

- No milestone. The next one is to be agreed with the maintainer.

## Next topics

- **Next milestone, the maintainer's decision (2026-12-03):** every mention of the original's maker and its site removed
  from the program (status bar, printed footer, About, clipboard data) and from the GitHub page (README, the
  repository description, AGENTS.md and the other docs, future release notes) — nothing in their place; docs/original
  and the old releases' notes stay. Also the small print follow-ups #341–#343.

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
