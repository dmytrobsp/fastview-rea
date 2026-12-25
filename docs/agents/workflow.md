# How work is done on CASTOR

The full workflow behind [AGENTS.md](../../AGENTS.md): where things stand, the queue, running a milestone, a unit
from brief to merge, recording decisions, verifying, committing. Runs of ours on Windows have their own page:
[windows-testing.md](windows-testing.md). The approach follows the maintainer's other project, adapted.

## Where things stand

Read, in this order:

1. [docs/PROGRESS.md](../PROGRESS.md) — the latest release, the milestone in flight, the next topics. A short
   current-state page: rewritten when things change, never appended to.
2. The open milestone's issues: `gh issue list -m <milestone>`, and its pull requests: `gh pr list`.
3. The milestone's ledger in [docs/milestones/](../milestones/README.md): the start sitting's answers, the units, what
   happened to each.
4. `git log --oneline -20`, `git status`, `python3 tools/milestone/milestone.py ls`, the latest CI runs
   (`gh run list -L 5`).

Never re-run a unit the ledger or `git log` shows done.

## The queue: GitHub Issues

Everything to do is an issue; nothing is queued in a file — not in a doc, not in a plan.

- **Milestones**: one per coming release (`0.4.0`, …) plus `later`. When a release milestone is open, take its
  issues. When none is open, don't pick from `later` on your own: propose a milestone (a few related issues, and why
  they go together); the maintainer decides.
- **Labels**: the kind (`bug`, `minor`, `feature`, `known-issue` — a known limitation, `improvement` — a deliberate
  change to how CASTOR behaves); `area:*` (ui, diagrams, formats, formulas, omp, print, scaling, windows, tools, docs,
  ci); `size:s` / `size:m` / `size:l` (`l` needs a design first); `needs-vm` (needs a run in a Windows clone);
  `needs-user` (a decision only the maintainer can make); `process` (how the work gets done); `triage` (a report
  nobody has looked at yet — the issue forms set it); `accepted` (closed: a limitation the maintainer accepted, see
  below).
  `-label:triage` is the curated queue.
- **Commits that fix an issue** say `Fixes #N` (the pull request too).
- **New items** — a residual a unit leaves, a bug found on the way, a review finding outside the unit's scope, a wish
  the maintainer adds — become issues with public wording. Only the controller files them; for a batch, show the
  maintainer the drafts first. A residual is never left as a line in a doc: the doc links the issue
  (`Residual: #N`).
- **Decisions live in docs, issues are their entry points.** A change of behaviour is explained by the pull request
  that makes it (what CASTOR did, what it does now, the reason, the issue) and by the code's comments and tests; a
  large one by its design in [docs/design/](../design/README.md). A limitation the maintainer accepts — hard to lift
  for little benefit, or out of scope — is a line in [KNOWN-LIMITS.md](../KNOWN-LIMITS.md) (what CASTOR does not do,
  why, the issue), and its issue is closed as not planned with the `accepted` label and a link to the line. Only the
  maintainer accepts a limitation; agents propose.
- **User reports** (often in Ukrainian or Russian) stay open as filed; the controller splits them into issues it can
  work, links them, and doesn't close or comment on the reporter's issue without the maintainer.

## Running a milestone

One controller session drives a milestone; implementers run at once in their own worktrees; the maintainer answers
questions at the start and looks again at the end.

- **A unit** is one issue, or a few related ones: its own branch `m/<milestone>/<unit>`, its own worktree with its
  own `target/`, its own implementer, its own pull request into `milestone/<milestone>`. Small same-shape items (a few
  one-line fixes, several constants, a batch of dialogs) go to **one** implementer as one unit, never one agent each:
  every unit costs a brief, a review, a gate and CI whatever its size.
- **A `size:l` issue is designed before it is built** ([Designing a large issue](#designing-a-large-issue)): it gets
  its own milestone, or its design is approved before the milestone's first dispatch.
- **The controller** is the only agent that talks to the maintainer, pushes, opens or edits pull requests, files
  issues, or writes KNOWN-LIMITS.md and the ledger. It plans units and their order, writes
  briefs, dispatches implementers and reviewers, answers implementers' questions, runs the merge gate, the final
  review and the report. It keeps its own context lean: short reports, details in scratch files.
- **Agent ids**: the controller keeps every background agent's id in its scratch folder (`agents.md`: unit, role, id),
  so a fix round, a conflict or a lost session can resume the agent with its context.
- **Never wait on a notice alone.** After every dispatch or resume (implementer, reviewer, re-reviewer), the controller
  starts `tools/watch-report.sh FILE PATTERN MAX_SECONDS` in the background on the file the agent must write (the
  report's next `# Round N` heading, the review's `Assessment`), with a time cap. Its exit wakes the controller whether
  or not the agent's own completion notice arrives; TIMEOUT means look at the agent now. Why: on 0.5.0 an implementer
  left a background command waiting on stdin; its run never ended, so no completion notice came, the next round's
  message landed in that same run, and its second hand-back was refused — the milestone sat idle for 7½ hours with
  the round done. A notice saying an agent is "waiting on its own background work" means its run is still open: stop
  its leftovers (or have it stop them) before sending it new work.
- **How many at once**: three implementers that build; at most three Windows clones exist at once (each 6.5 GB of
  RAM; `<claim tool> slot status` shows the room), so units needing clone runs are staggered.
- **The model, chosen per dispatch and always named** (an omitted model silently inherits the session's most
  expensive one):
  - **mechanical** work — a clear spec, one or two files, constants, a batch of similar edits: the fast, cheap model;
  - **integration and judgment** — several files, debugging, clone runs: the standard model;
  - **reviews, the final review, design and fix rounds 4–5**: the most capable model.
  Fewer turns beat a cheaper token: escalate as soon as an implementer is stuck rather than letting it loop.
- **Rulings, not stalls.** A decision the controller makes without the maintainer — a conflict, an ambiguity, a
  question the maintainer's answers already cover — is made, not parked, and written to the ledger as
  `Ruling: <what> — <why> — <what it costs if wrong>`. The milestone pull request lists every ruling. Only what
  changes the product's behaviour beyond the agreed answers, an irreversible or outward-facing action, or a
  security / user-data question goes to the maintainer.

### The start sitting

1. Agree on the milestone's issues: proposed by the controller when none is open, decided by the maintainer.
2. The controller reads every issue, its history and the code it touches, then brings, in one message, every question
   the milestone needs answered (behaviour, `needs-user` items) and its batching:
   which units run at once because they touch separate code, which wait for another, which small items are bundled
   into one unit, which model each unit gets, and why. A `size:l` issue is raised here: it moves to a milestone of its
   own, or gets its design first.
3. The answers and the batching go into the milestone's file in [docs/milestones/](../milestones/README.md),
   committed on `main` before the first dispatch.

### Designing a large issue

A `size:l` issue (a feature, a subsystem, anything the maintainer wants to shape) is designed before any code:

1. **Brainstorm** with the maintainer: one question at a time, each with the controller's recommendation; a small
   visual question gets one concrete proposal in prose rather than a list of options. Think through how a click or a
   key reaches the behaviour before ruling on selection or focus. How CASTOR behaves today is read first (the code,
   a headless dump, a clone), so questions are about choices, not facts.
2. **Design** in `docs/design/<date>-<topic>.md`: the intent in the maintainer's words, how CASTOR behaves today,
   goals, non-goals, constraints (the hard rules that bind it), how it will be
   verified (UNIT, VM), and what is decided, what is guessed and what is open.
3. **A builder's read**: a fresh agent, on the most capable model, reads the design as the one who would build it and
   lists its questions and gaps; the answers go into the design under "Answers for the builder".
4. **The maintainer approves** the design.
5. **The plan**, in the milestone's file: Global Constraints (the hard rules and the design's binding values, copied
   verbatim — every brief and every reviewer gets them), then units small enough for one implementer each, with the
   files, the interfaces, the test to write first and the checks.

### Branches and worktrees

`tools/milestone/milestone.py` does the git part (exit 0 done, 2 refused, 3 merge conflict):
`start NAME` (branch `milestone/NAME` from `main` and the gate worktree `<root>/NAME/_gate`), `add NAME UNIT` (branch
`m/NAME/UNIT` and its worktree from the milestone tip), `gate NAME UNIT` (merge `--no-ff` into the gate), `ungate
NAME`, `rm NAME UNIT`, `end NAME`, `ls`. The root is `$FV_WORKTREES` or `<repository>-worktrees` beside the
repository. Only the controller runs it. Pushes run from the main checkout, which stays on `main`.

### A unit, from brief to merge

1. **Brief.** A file, `<scratch>/<milestone>/<unit>/brief.md`, written with the Write tool, then dispatched in the
   background with the model named; the dispatch message gives the brief's path and the **report file's** path
   (`<scratch>/<milestone>/<unit>/report.md`), not the brief's text. The report file is the unit's memory: every round
   appends to it, a resumed or replaced implementer reads it first, and the reviewer gets it with the brief. The brief
   holds: the issue(s) and the maintainer's answers; the worktree, branch and the main checkout's absolute path
   (`CLAUDE.local.md` is only there); the hard rules of AGENTS.md (publishing, user data, shell, identity and trailer,
   guard); the clone rules of [windows-testing.md](windows-testing.md) with the unit's own `FV_CLONE` file; and the
   limits: **never `git push`, never `gh pr` / `gh issue` writes, never edit KNOWN-LIMITS.md or the milestone
   ledger** (the report carries the drafts), never run `milestone.py`, **never dispatch subagents** (no reviewers of
   its own: the review is the controller's); and the background rule: **every background command and Monitor ended
   before the final message**, stdin closed on any command that might read it, and a refused hand-back answered with
   SendMessage to the controller. A change users see updates the docs that describe it (README.md, a design) in the
   unit. The controller records the base commit and starts the report watchdog (above).
2. **Implementation.** Reproduce first (headless or in a clone); the test that fails without the fix (shown failing,
   by reverting the fix); `tools/gates.sh` → GATES-OK; one commit per logical step. The implementer reviews its own
   diff before reporting, but that never replaces the independent review.
3. **The report** — appended to the report file (each round under its own heading); the message back to the
   controller is only the status line and the file's path. The unit is not done while anything below is open:
   - **Status**, one of four:
     - **DONE**;
     - **DONE_WITH_CONCERNS** — done, with doubts listed; the controller reads them before the review (doubts
       about correctness or scope are settled first);
     - **NEEDS_CONTEXT** — information the brief lacked (a file, a decision already made, a record); the controller
       supplies it and resumes the implementer;
     - **BLOCKED** — a question or an obstacle, with the recommended answer; the controller rules (ledger) or asks
       the maintainer, or changes something — more context, a stronger model, a smaller task — and resumes; never
       the same retry unchanged.
   - **Fixed**: what changed, commits; the **evidence** — each test that failed before the fix with the command run
     and its output (the failing line), and `tools/gates.sh`'s last lines. "Tests pass" without output is not
     evidence.
   - **Follow-ups**: out-of-scope items found, each as a draft issue (title, a few lines, public wording).
   - **Dropped**: true nits only, one line each with why.
   - **Verified how**: UNIT (tests), VM (a clone run, what was seen), NOT (not exercised, and why).
   - **Drafts**: the pull request body (in prose: what CASTOR did, what it does now and why, how it was checked),
     and a KNOWN-LIMITS.md line where the unit leaves a limitation for the maintainer to accept.
4. **Controller's check.** The controller runs the publish guard and the user-data check over every new commit and
   the body (`git log -p` of the range and the body in a scratch folder, compared field by field and line by line
   against the users' records, where `CLAUDE.local.md` says they are kept — any value taken from one is a finding,
   however generic it looks), then pushes
   (`git push -u origin <unit branch>`) and opens or updates the pull request (`--base milestone/NAME`, `Fixes #N`,
   milestone set). CI runs on it, and the controller reads that run's result before each review and re-review (`gh pr checks`; a conflicting pull request runs no CI — merge the milestone tip first): a red platform the unit's own Linux gates can't show (a Windows runtime difference, once) goes into the next fix round. The controller doesn't judge the code here: that is the review's job.
5. **Task review** by an independent reviewer — never the implementer, never a reviewer the implementer dispatched,
   never the controller ([review.md](review.md) has the prompts):
   - The controller writes a **review package** (the commit list, `git diff --stat` and `git diff -U10` for
     BASE..HEAD, BASE being the commit recorded before dispatch — never `HEAD~1`) to a file and gives the reviewer
     its path, the brief and the report file. The package never enters the controller's context.
   - Two verdicts are required: **spec** (does it do what the issue and the maintainer's answers require — nothing
     missing, extra or misunderstood) and **quality** (correct, tested — each test failing without its fix —, no
     publishing breach), with findings graded Critical / Important / Minor, each with file:line.
   - The controller never pre-judges: no "don't flag X" in a reviewer's prompt.
6. **The fix loop** runs while the review has a spec ❌ or a Critical / Important finding. Minors don't enter it: they
   go to the ledger as deferred minors for the final review to triage. A round is one fix dispatch plus one **scoped
   re-review** (the findings list and the fix diff only, FIX_BASE..HEAD; each finding ADDRESSED or NOT ADDRESSED;
   new breakage in the fix diff joins the list; observations outside it go to the ledger). Rounds 1–3 resume the
   same implementer with the findings verbatim; rounds 4–5 go to a fresh implementer on a more capable model ("a
   prior implementer tried N times; read the report file"). **The implementer checks each finding before acting
   on it**: it verifies the claim against the code (and, where it concerns a run, in a clone); a
   finding it believes wrong it answers in its report — "not a defect, because …", with the evidence — instead of
   complying. The controller rules on a disputed finding (a ledger line; the re-reviewer sees both sides); agreement
   for its own sake is not a fix. After round 5 the controller adjudicates each open
   finding — parked with a ruling, or ruled on when later work builds on it — and every adjudication is a ledger
   line. The controller never fixes findings itself, and never ends the loop early by ruling. Each round goes to the
   ledger: `<unit>: fix round R/5 (X addressed, Y open — …; commits a..b)`.
7. **Merge gate**, one unit at a time, after a clean review (or the breaker), never rewriting a pushed branch:
   1. the pull request's head equals the local unit branch; CI green on it;
   2. `milestone.py gate NAME UNIT`; `tools/gates.sh` in the gate worktree on the merge result;
   3. `git push origin milestone/NAME` from the main checkout (GitHub marks the pull request merged);
   4. the ledger line (`<unit>: complete (a..b, review clean)` or with the parked count), and a KNOWN-LIMITS.md line
      the maintainer accepted, committed on `main`; the follow-up issues filed; `milestone.py rm NAME UNIT`.
   A red gate: `ungate`, the unit goes back to its implementer (it merges the milestone tip into its branch and
   fixes it); a conflict the same way.

### The end of a milestone

1. All units merged. A **final whole-milestone review** (the milestone branch against `main`, as a review package)
   by a fresh reviewer on the most capable model, pointed at the ledger's deferred minors and parked findings to
   triage. Its findings go to **one** fix implementer as a single list, then **one** scoped re-review; residual
   findings are adjudicated as in the breaker. No second fix wave: what is left goes to the maintainer.
2. The checks: `tools/gates.sh`, the Windows test executable run in a clone, ours in a clone for each fixed
   issue's scenario.
3. **The milestone pull request** (`milestone/NAME` into `main`) with the report: per unit what changed and how it
   was verified, the behaviour changes, the follow-ups filed, the health line, and **every ruling the controller made**
   (from the ledger, in order, each with what it costs if wrong). The maintainer says "merge"; the controller merges
   with a merge commit (not squashed, so `Fixes #N` closes the issues), runs the gates on `main`, pushes.
4. **Cleanup**: unit and gate worktrees removed (`rm`, `end`), the milestone's own branches deleted on GitHub and
   locally, the GitHub milestone closed once nothing is open in it, clones removed. A release follows only on the
   maintainer's word.

## Recording decisions

- **Behaviour**: the pull request body says what CASTOR did, what it does now, why and how it was checked; the code's
  comments say what it does and why, in their own terms; a test pins it.
- **Large changes**: the design in [docs/design/](../design/README.md), approved before the build.
- **A milestone**: the start sitting's answers, the rulings and the events in its ledger
  ([docs/milestones/](../milestones/README.md)), written on `main` by the controller, so units never conflict over it.
- **Limits**: an accepted limitation as a line in [KNOWN-LIMITS.md](../KNOWN-LIMITS.md), with its issue.
- None of these is a task list: what is still to do is an issue.

## Making a change

- **Small verified steps**: one focused change, verified, committed; then the next.
- **Test first**: the failing test, shown failing, then the fix. A test that passes without the fix proves nothing.
- **Look at ours headless**: `FV_WINDOW_DUMP=<png> FV_WINDOW_SIZE=1280,800 FV_WINDOW_RECORD=<cfg>
  FV_WINDOW_CLICK=x,y FV_WINDOW_HOVER=x,y cargo test -p fastview-gui --bin castor window_dump` (the `window_dump`
  test lists every knob); read pixel columns with `convert x.png -crop 1xN+X+Y txt:-`.
- **Judged on its merits**: what the issue and the maintainer's answers ask, sensible behaviour, tests that pin it;
  small deviations from a design or mock-up (a pixel, a font width) are noted, not chased.

## The gates and their speed

`tools/gates.sh` runs clippy, `cargo check` of the program as it ships (without the dev-dependencies, so without the
test handles of `castor-raster`), the whole test suite, the engine's tests again with `--release` (one to two minutes cold,
a few seconds warm; CI does the same on every platform), the publish guard and the conflict-marker check. Since 0.10.1 the
root `Cargo.toml` builds the dependencies at `opt-level = 2` without debug info and our own crates with line tables
only (backtraces keep file and line); test builds compile our own crates at `opt-level = 1` (`cargo build` / `run`
keep level 0 for our own crates). For variables in a debugger: `CARGO_PROFILE_DEV_DEBUG=2 cargo build`. CI's cache of
the check job does not see the profiles: after changing one, change its `prefix-key` in `ci.yml` (the build job's cache
does not see `[profile.release]` either: give it a `prefix-key` when that changes). The Windows-target
clippy pass and check are skipped on a host whose triple is that target (they would do everything a second time); on
Linux they stay the cross-check.

Measured with the Windows GNU toolchain, levels 1, 2 and 3 agree; level 0 differed in the last bit of about one square
in 2000 (`x.powi(2)` called the library). Level 1 is what we measured and use. Level 2 used to fail a
test of `fvb-core` that compared with a sine folded at compile time; that test is fixed (#500), so level 2 can be
measured again. In such a test, pass literals through `std::hint::black_box`.

`castor-raster` (the page description, the rasteriser and the vector walker, #489) is the one exception: it is built at
`opt-level = 3` in debug and test builds. It was split out for the boundary (it cannot name the program). The level
gives the test run nothing measurable (2026-12-24, the Windows PC, the `castor` tests three times each, alternating:
46-52 s before the split, 47-48 s after it at level 1, 47-50 s at level 3); incremental test builds did not change
measurably either.

Measured 2026-12-24 on the Windows PC (20 cores, 28 threads), before (0.10.0) / after; cold = an empty target folder,
warm = nothing changed:

| Step | Before, cold | After, cold | Before, warm | After, warm |
|---|---|---|---|---|
| clippy | 78 s | 93 s | 1 s | 1 s |
| clippy, Windows target (skipped here now) | 79 s | - | 1 s | - |
| test build | 119 s | 159 s | 1 s | 1 s |
| test run | 557 s | 56 s | not measured | 58 s |
| clippy + test build + test run | 833 s | 309 s | not measured | about 60 s |

The `castor` test executable went from 480 MB to 120 MB. The test list (1730 entries) and the results (1728 passed,
2 ignored) are the same, the golden page hashes included. The publish guard over the whole history takes about
6 s (#485; 384 s before). The table is from before #514: with the printed diagram pages' test split into parts, the test run
on a quiet PC went from 34.9 to 17.9 s.

Tried and left out (#487, 2026-12-24, the same PC with no other build running; every run passed all its tests):

| What | Today | With it |
|---|---|---|
| cargo-nextest 0.9.154: the test run on a warm tree, median of 3 | 48 s | 45 s |
| sccache 0.23.0: two new worktrees at once, until both gates end | 496 s (one run) | 396 and 401 s |
| sccache: the same two after an edit of the engine | 187 s (one run) | 187 and 189 s |

(Both worktrees ran the gates as they were before #489: no `cargo check` step, and here without the publish guard.
sccache's cache had been filled by an earlier build of the same commit; an empty cache was not timed. The run with
separate targets came first. This table and the one above are from different sittings: compare within a row only.)

- **cargo-nextest**: one test (`the_printed_diagram_pages_with_content_are_unchanged`, split into parts that run side
  by side since, #514) took 41 s of the 45 s run, with the others beside it, so another runner could not shorten the run
  much. Not worth a second way to run the tests.
- **sccache** saves about 100 s when two new worktrees build for the first time, and nothing after that. Not worth a
  compiler wrapper on every machine.
- **One `CARGO_TARGET_DIR` for several worktrees can give wrong results: never set it.** Two checkouts write artifacts
  of the same names, and cargo goes by their times: a build in one worktree silently ran the other's code.

## Verification and honesty

- Every unit says what was checked how: **UNIT** (tests), **VM** (ours in a Windows clone, with what was
  seen), **NOT** (written, not exercised — and why). Never round it up.
- Evidence before claims: run the command, read the output, then say it passed.
- A failing test is never put down to the machine: find the cause.

## Commits and pushes

- **One step, one commit**; `git add` / `git commit` with explicit paths; never a scripted edit chained with a commit.
- **The trailer** names the model; the repository's identity is never changed.
- **Pushes**: `main` (docs, ledger, tooling) in batches, never tiny commits alone; unit and milestone branches by the
  controller as above. Tags, releases, force-pushes, deleting on GitHub and merging a milestone into `main` need the
  maintainer's word.
- **CI** runs on pushes to `main` and on every pull request: the publish guard over the whole history, clippy, tests,
  the release builds. Watch it after a push that runs it.
