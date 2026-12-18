# Archive: the work on the earlier program

CASTOR began as a clean-room reconstruction of an earlier Windows fault-record viewer (FastView 5.2.1). From
milestone 0.10.0 («Відокремлення», issue #446) CASTOR is an independent program, and everything about that earlier
program leaves `main`. This branch keeps what had already been published about it, in one place, so that nothing is
lost when `main` drops it.

- Made: 2026-12-18.
- From: `origin/main` at `25f8379814f2defef9c02b3ada221a5b615e824d` (CASTOR 0.9.0 released).
- The branch is an orphan: it shares no history with `main` and holds only this folder. It is not meant to be
  merged anywhere.

## What is here

| Folder | What |
|---|---|
| `repo/` | Copies of committed files from `main` at the commit above (`git archive`, nothing uncommitted): `docs/original/` (the record `L1`–`L9.x` and the specs), `index/` (the factual indexes), `docs/history/`, `docs/milestones/`, `docs/agents/`, `AGENTS.md`, `README.md`, `docs/IMPROVEMENTS.md`, `docs/ACCEPTED-DIFFERENCES.md`, `tools/README.md`, the analysis tools (`regen-dumps.sh`, `coverage.py`, `index.py`, `symbols_export.py`, `ghidra_dump.py`, `msgmaps.py`, `vt.py`, `show.py`, `peimports.py`, `pestr.py`, `dlg_templates.py`, `carve_cabs.py`, `pngcrop.py`) and the Windows clone harness `tools/vm/` as it was, with the runs of the earlier program. Paths inside `repo/` are the paths in `main`. |
| `github/issues/` | Every issue of `dmytrobsp/fastview-rea` as of the date above, one Markdown file each (`NNNN.md`: title, state, labels, milestone, author, dates, body, every comment) and an index, `README.md`. |
| `github/pulls/` | Every pull request the same way (title, state, branches, body, review bodies, review comments, comments), with an index. |
| `github/releases.md` | Every release: tag, title, date, asset names and the notes. |

The issues, pull requests and releases themselves stay on GitHub; these are exports made with `gh api`.

## What is not here

The earlier program itself, raw analysis output (disassembly, decompiler output, resource and string dumps) and
users' records were never published and are not published here. They are kept only on the development machine, in
its local archive.
