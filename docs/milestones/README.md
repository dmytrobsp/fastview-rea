# Milestones

One file per milestone, `<name>.md` (e.g. [0.9.0.md](0.9.0.md)): its plan and its ledger — what was agreed at the
start and what happened to each unit. It is how the work resumes after a crash, a lost session or on another machine.
The workflow around it: [Running a milestone](../agents/workflow.md#running-a-milestone).

## The ledgers

- [0.7.3](0.7.3.md) — vector printing with the system's print window and page setup, the user's fixes after 0.7.2
  (released 2026-12-03).
- [0.8.0](0.8.0.md) — the name CASTOR, the new layout and look, the interface languages, display scaling (released
  2026-12-14).
- [0.9.0](0.9.0.md) — several diagrams per type, diagram windows outside the main window, zoom and pan of the planes
  (released 2026-12-18).
- [0.10.0](0.10.0.md) — CASTOR stands alone; channel-name formats and colours, black lane lines, per-group views,
  COMTRADE 1999 / 2013, undo for view and settings changes (released 2026-12-23).
- [0.10.1](0.10.1.md) — code order: refactoring with no behaviour change, and faster gates (released 2026-12-28).
- [0.11.0](0.11.0.md) — the diagram windows redesigned, two ways to save in any standard and format, deleting, duplicating and moving
  channels, display limits, an added time axis (released 2027-01-01).
- [0.12.0](0.12.0.md) — the bugs left after 0.11.0, then marks, snapping visors, harmonics, sections of channels, a round time scale, a small ribbon (open).

Older ledgers are archived. The `IMPROVEMENTS.md` and `ACCEPTED-DIFFERENCES.md` that older ledgers name were retired in
0.10.0; live limits are in [KNOWN-LIMITS.md](../KNOWN-LIMITS.md).

## Where

Committed on `main` (not on the milestone branch), by the controller only, in docs-only commits: the plan part
before the first dispatch, then an entry at every event. Bulky scratch — briefs, review packages, reports, agent ids —
stays in the controller's scratch folder, uncommitted.

## What goes in

**The plan** (at the top):

- The milestone's issues and why they go together; the start sitting's answers, with the date and the maintainer's
  words where they matter.
- The units (unit → issues, branch, pull request) and the batching: which run at once, which wait, and why.

**The ledger** (below it), one short line per event, in order:

- **Per unit**: dispatched (base commit), its commits, the controller's check, pushed, review rounds, the gate
  (conflicts, red runs), merged (time).
- **What was checked**: UNIT, VM (a clone run, what was seen), NOT (and why).
- **Rulings**: a decision the controller made without the maintainer, with what it costs if wrong.
- **The maintainer's decisions**, with the date.
- **Not fixed**: a nit dropped (why); an item filed (`#N`) because it is out of scope or the maintainer's call.
- **Outside events**: a red CI run and its fix, a refused action, no clone room.
- **At the end**: the final review's outcome, the checks, the milestone pull request, a short retro.

Nothing private: no user data, no machine or account names, no emails. Public wording, as in commits and issues.
