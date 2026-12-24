# CASTOR — instructions for coding agents

CASTOR (COMTRADE Analysis & Synthesis Tool for Oscillogram Records; repository `dmytrobsp/fastview-rea`) is a
cross-platform Rust / egui program for relay-protection engineers: it views fault records (COMTRADE),
computes and analyses channels, and plots protection characteristics. It is an independent program: a change is
judged on the maintainer's decisions, sensible behaviour and its tests. One maintainer owns the project and the GitHub
repository `dmytrobsp/fastview-rea`; agents do most of the building. This page is the front door: the rules that
always apply and the workflow in short.

**Read `CLAUDE.local.md` in the main checkout** (git-ignored; a worktree has none, so the brief gives its path): it
holds this machine's specifics — the shared test boxes and the claim tool, the Windows clones, where the users'
records are kept.

## Where things are

| Path | What |
|---|---|
| `crates/fvb-core` | the engine: readers / writers (COMTRADE, `.cff`), formulas, signal maths, `.fvb` characteristics |
| `crates/castor-raster` | the printed page as egui shapes (`scene`), its CPU rasteriser (`raster`) and the vector walker (`vector`); over egui and a font parser, it knows nothing of the program; its test handles are behind the feature `test-support` |
| `crates/fastview-gui` | the egui application (`castor`; the crate keeps its early name until the repository is renamed): views, ribbon, panes, dialogs, printing, the software runner |
| [docs/PROGRESS.md](docs/PROGRESS.md) | where the project stands now: latest release, the milestone in flight, next topics |
| [docs/KNOWN-LIMITS.md](docs/KNOWN-LIMITS.md) | what CASTOR does not do, or does only in part, and why |
| [docs/comtrade.md](docs/comtrade.md) | the COMTRADE rules CASTOR reads and writes by, revision by revision |
| [docs/milestones/](docs/milestones/README.md) | each milestone's plan and committed ledger |
| [docs/design/](docs/design/README.md) | designs of large issues, approved before they are built |
| `docs/agents/` | for agents: [workflow.md](docs/agents/workflow.md), [review.md](docs/agents/review.md), [windows-testing.md](docs/agents/windows-testing.md) |
| `tools/` | synthetic records and the user-data check, the publish guard, the VM / clone harness, the milestone helper, the gates ([tools/README.md](tools/README.md)) |

The work queue is [GitHub Issues](https://github.com/dmytrobsp/fastview-rea/issues) (milestones, labels), not a file.

## Build and test

```sh
cargo build                                             # target/debug/castor
cargo test --workspace                                  # the whole suite, before every Rust commit
tools/gates.sh                                          # clippy, check as shipped, all tests, engine tests --release, publish guard: GATES-OK
cargo build -p fastview-gui --release --target x86_64-pc-windows-gnu   # ours for a Windows clone
python3 -I -m unittest discover -s tools/milestone -p 'test_*.py'      # the milestone helper's tests
```

Run `tools/gates.sh` as its own command, never chained with a commit.

The Rust toolchain is pinned in `rust-toolchain.toml` (local builds and CI use it; rustup installs it on first use);
bump it on purpose: change `channel` in that one file, run `tools/gates.sh`, and let CI confirm on the platforms it
checks (Linux, Windows and macOS).

## Hard rules

- **Never publish third-party programs or raw analysis output.** Never commit or push binaries or installers
  (`.exe`, `.dll`, `.chm`, `.cab`, `.msi`) or any part of a third-party program (help, resources, artwork),
  disassembly or decompiler output, resource / string / dialog dumps, or anything from the git-ignored local
  folders. What is published is our own work: the Rust code, the documents, the tools, the synthetic test records.
  Commits, pull requests, issues and comments describe behaviour in prose.
- **Never publish user data.** Records users send stay local, outside the repository (`CLAUDE.local.md` says where
  they are kept on a machine): never commit them, never copy their names, values, file names or numbers into tests,
  commits, issues or pull requests. Tests use synthetic records with the same features (`tools/records/`), and
  `tools/records/userdata_check.py` checks that nothing was copied.
- **The publish guard.** `git config core.hooksPath tools/git-hooks` enables the pre-commit and pre-push hooks; they
  run `tools/publish_guard.py` (forbidden paths, oversized files, binaries, disassembly- or pseudocode-looking lines,
  banned names, non-approved emails). CI runs it over the whole history first. Never bypass it (`--no-verify`) and
  never weaken its rules to make a commit pass — fix the commit instead.
- **Commit identity.** Commits use the repository's configured identity (`git config --local user.email`); never
  change it, never put another email into an author, committer or message. `tools/publish_guard.py` holds the
  allowlist. The trailer: `Co-Authored-By: Claude <model> <noreply@anthropic.com>`, naming the model that did the work.
- **Shell.** Agent shells are bash even though the maintainer's login shell is fish: `NAME=value`, never
  `set NAME value`; start every multi-command script with `set -euo pipefail`. Never run a recursive `rm`, `chmod`,
  `chown`, `mv`, `cp` (or `find -delete`) on a path built from a variable: the literal path, or `${VAR:?}` after
  checking it is set and lies where you expect. (An empty variable once turned `chmod -R 700 $S/home` into
  `chmod -R 700 /home`.) No redirects to `/dev/stdin`; close stdin (`</dev/null`) for claim-tool commands in loops.
- **Shared test boxes** (the Windows VM, the Mac) are used only under a claim, through the claim tool named in
  `CLAUDE.local.md`. Runs of ours on Windows go to **throwaway Windows clones**
  ([windows-testing.md](docs/agents/windows-testing.md)), never the shared Windows VM. Never shut down, restart or
  revert a shared box.
- **Nothing on the maintainer's screen**: no screenshots of the real desktop, no windows popping up on it. Look at
  ours through the headless window dump, or in a clone. The program starts other programs and opens addresses only
  through `crate::shell` (a test records the request instead; `clippy.toml` forbids the direct calls), and a test's
  settings folder is its own temporary one, never the user's.
- **Judged on its merits.** A change does what its issue and the maintainer's answers ask, behaves sensibly and is
  pinned by tests; small deviations from a design or mock-up (a pixel, a font width) are noted, not chased. A
  limitation the maintainer accepts is recorded in [KNOWN-LIMITS.md](docs/KNOWN-LIMITS.md) and its issue closed with
  the `accepted` label; until then it is an open issue.
- **A refused action** (a permission prompt, a safety check): stop, check `git status` for partial writes, explain,
  and give the maintainer the exact command. Never reword or retry it to get around the refusal.
- **The maintainer's word** is needed for: tags and releases, force-pushes and history rewrites, deleting anything on
  GitHub (other than a merged milestone's own branches), repository settings, merging a milestone into `main`.
  Routine pushes of `main` (docs, the milestone ledger, tooling) and of milestone / unit branches need no asking.

## The workflow in short

Full text: [docs/agents/workflow.md](docs/agents/workflow.md).

1. **Where we are**: [docs/PROGRESS.md](docs/PROGRESS.md), the open milestone's issues
   (`gh issue list -m <milestone>`), its ledger in [docs/milestones/](docs/milestones/README.md), `git log`, the
   open pull requests.
2. **Pick work** from the open milestone. With none open, propose one (a few related issues, and why); the
   maintainer decides. `needs-user` issues wait for the maintainer; `triage` ones are reports nobody has looked at.
3. **A milestone** runs with one controller and several implementers, one unit (an issue or a few) per branch and
   pull request into `milestone/<name>`. Only the controller talks to the maintainer, pushes, opens pull requests and
   files issues.
4. **A unit is done only when it is done**: every in-scope problem fixed (review findings too), questions asked and
   answered, follow-ups listed for the controller to file as issues. Never report done with something known left.
   Every unit is reviewed by an independent reviewer the controller dispatches (never the implementer's own), in a
   fix loop of at most five rounds, each with a scoped re-review ([review.md](docs/agents/review.md)).
5. **Large issues are designed first** (`size:l`): brainstorm with the maintainer, a design in `docs/design/`, a fresh
   builder's read, the maintainer's approval, then a plan with Global Constraints. Each dispatch names its model
   (cheap for mechanical work, standard for judgment, the most capable for reviews and design).
6. **Build in small verified steps**: the test that fails without the fix first, `tools/gates.sh` green, one commit
   each. Say what was checked how (UNIT, VM, NOT).
7. **Record**: decisions live in docs — a design in [docs/design/](docs/design/README.md), a milestone's answers,
   rulings and events in its ledger, an accepted limitation in [KNOWN-LIMITS.md](docs/KNOWN-LIMITS.md); issues are
   their entry points. Anything left open is an issue, never a line in a file.
