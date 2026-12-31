# Tools

The project's own helpers: the gate run before every commit, the publish guard, the synthetic records and the
user-data check, the milestone helper, the review package, the controller's watchdog, and the harness for runs in
throwaway Windows clones ([`vm/`](vm/README.md)).

## Gates and the publish guard

`tools/gates.sh` runs clippy (the host, and the Windows gnu target when the host is another one; no warnings),
`cargo check` of the program as it ships (no dev-dependencies, so no test handles), the whole test suite, the engine's
tests again with `--release`, and the publish guard. It prints GATES-OK only when everything passed (logs in
`target/gates/`). Run it as its own command.

`python3 -I tools/publish_guard.py --staged | --range A..B | --all` keeps out of the history what must never be
published: third-party binaries and local analysis output (by path), files over the size limit, lines that look like
decompiler or disassembler output, names the project has dropped (held as SHA-256 hashes, so the guard does not
spell them; checked in what was added, and in the commit messages written, since the names were dropped; `--digest
WORD` prints a new name's hash), and identities that are not on the allowlist. `git config core.hooksPath
tools/git-hooks` runs it before every commit, on every commit message and before every push; CI runs `--all`. Its
tests: `python3 -I -m unittest discover -s tools -p 'test_publish_guard.py'` (CI runs them).

## The published Windows program

`python3 -I tools/exe_runtime.py castor.exe` lists the DLLs a Windows program imports and exits 1 when it needs those of
the C / C++ runtime: a clean Windows has no `VCRUNTIME140.dll`. The MSVC build links the runtime in
(`.cargo/config.toml`), and CI checks the program it publishes with this. A MinGW build is refused too, though it starts:
it needs only the universal C runtime, a part of Windows 10 and later. Its tests:
`python3 -I -m unittest discover -s tools -p 'test_exe_runtime.py'` (CI runs them).

## Synthetic records

Users' records never go into the repository, so tests need records with the same *structure* and made-up
contents. `python3 -I tools/records/synth_record.py SRC.cfg OUTDIR [--seed N] [--stem NAME] [--rows N]` reads a
record (the `.cfg` and the `.dat` / `.hdr` beside it) as input only and writes a new one with the same COMTRADE
revision and extra lines, text encoding, BOM and line endings, channel counts and kinds (primary / secondary / P-S
fields, digital channels), rate segments (their number and ratios), data type (ASCII with the source's widths and
number styles, BINARY, binary32), analog scaling shape (the exponent of `a`, the range fields, samples spread
over the float32 range), `.hdr` presence and shape, and names cut mid-character (a U+FFFD, or half a UTF-8
sequence at a byte limit) — with every name, text, date, time, rate, time code (its sign and `h` shape kept, the offsets
invented), time-quality / leap-second symbol, factor and sample invented from the seed
(deterministic). It then runs the check below and draws again with the next seed on a clash (up to 50 times). The
source is read at run time; nothing about any source is in the code.

`python3 -I tools/records/userdata_check.py --source SRC.cfg [--source ...] [--max-rows N] OUT.cfg [OUT.cfg ...]` looks
for the source's own values in an output: text fields (names, station, device, dates, times, header lines, the file
name) and words of four letters or more, case-folded; identifying numbers by value (not 0, +-1, whole numbers up to
100, revision years, ADC and float32 ranges) in the `.cfg` / `.hdr` and non-whole data values of six or more digits;
whole `.cfg` / `.hdr` lines; the rate-segment lines and the time-code / quality lines as whole lines, short as they
are (a record's time code is its own value, not structure); phase and ccbm fields by channel position (apart from
format phases such as A, B, C, N, L1); and four-row windows of the analog samples, both of whole rows and of each
channel alone (six consecutive values of one channel, a spread of 16 or more for whole numbers, so that a copied
column shows even at a moderate amplitude while small whole-number samples of unrelated records do not meet by
chance), and, for a timestamp-only record, four consecutive steps of its time column (differences, so an offset does
not hide a copy). It prints counts only, never a value, and exits 1 on any match. It reads at
most `--max-rows` data rows of a record (default 2 000 000) and indexes at most 2 000 000 per-channel windows of it;
the generator's own check after each draw reads at most 200 000 rows of the source.

What the tools keep on purpose, and the check does not compare: the channel-count line and the channel numbers,
digital normal states and the first data row's digital states, format phases, standard units, the P/S flag, the
frequency line, the number of rate segments and the approximate ratios of their rates and sample counts, the layout
of the tokens in names and the punctuation of the `.hdr`, and the data type. A clean check therefore shows that no
value of the source was copied; it does not show that the *structure* is unrecognisable. **A record generated from a
user record stays local** (it is for local runs and for comparing readers); whether such an output may be committed
is the maintainer's decision. Committed fixtures come from hand-written sources, checked against the user records; the sources are committed too, so
`python3 -I tools/records/make_fixtures.py --against USER.cfg [USER2.cfg ...]` checks each hand-written source against the
user records (counts only) and has to be run, with every user record, before a source is changed or added.
Besides a `.cfg` with its `.dat` / `.hdr`, a source may be a **timestamp-only** record (`0` rate segments, one `0,N`
line: the output has the same two lines with an invented count and invented, irregular, increasing instants), a
single-file **`.cff`** (the sections `--- file type: KIND ---` in the source's order, the data section last with its
byte count after a colon or running to the end of the file; every text section, INF and SET too, is invented like a
`.hdr` and checked like one; the BOM, encoding and line endings are kept; the data marker gets the new byte count),
or (as a source of the **user-data check only**) an OSC2 **`.osc`**: the project no longer opens `.osc` (#59), so the generator refuses it,
but the check still indexes an `.osc`'s names, calibration numbers, ratios, timing codes, trigger moment and sample windows like the fields of a
`.cfg`, so a user's `.osc` can never leak into a fixture. Marker lines of a `.cff` are written in their plain form, whatever else the source's line
held is not copied. Layouts the tools cannot take (a `.cff` without a CFG or DAT section, with text before its first section or a section after
the data) are refused with a message.

`tools/records/make_fixtures.py [--check]` rebuilds `crates/fvb-core/tests/data/generated/` from six hand-written
sources (invented, in the script: a 2013 record with a BOM, a 1999 BINARY one, a cut-name binary32 one, a 1991 one,
a timestamp-only one, a `.cff`) with fixed seeds; `crates/fvb-core/tests/generated_records.rs` reads them (the fixtures are compiled into the
test executable and written to the temporary directory on first use, so an executable cross-built for Windows runs on a
clone as it is). The tools' tests: `python3 -I -m unittest discover -s tools/records -p 'test_*.py'` (CI runs them).

## The milestone helper

`python3 tools/milestone/milestone.py start|add|gate|ungate|rm|end|ls` does
the git part of running a milestone with several implementers at once: the
milestone branch, a worktree per unit, the merge gate
([`../docs/agents/workflow.md`](../docs/agents/workflow.md#branches-and-worktrees)).
Its tests: `python3 -I -m unittest discover -s tools/milestone -p 'test_*.py'`
(CI runs them).

`tools/review-package.sh BASE HEAD OUT` writes a unit's review package (commits, stat, diff with
context) for an independent reviewer ([`../docs/agents/review.md`](../docs/agents/review.md)).

`tools/watch-report.sh FILE PATTERN MAX_SECONDS [LABEL]` is the controller's watchdog for a dispatched agent: it exits
when FILE gains a line matching PATTERN (READY) or after MAX_SECONDS (TIMEOUT), so the controller is woken even when an
agent's completion notice never arrives ([`../docs/agents/workflow.md`](../docs/agents/workflow.md)).
