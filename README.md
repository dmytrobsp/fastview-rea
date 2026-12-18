# CASTOR

**COMTRADE Analysis & Synthesis Tool for Oscillogram Records**

[![CI](https://github.com/dmytrobsp/fastview-rea/actions/workflows/ci.yml/badge.svg)](https://github.com/dmytrobsp/fastview-rea/actions/workflows/ci.yml)

A clean-room, cross-platform (Linux **and** Windows) reconstruction in Rust of a
Windows relay-protection oscillogram & characteristic analysis tool (the
*original*): it views fault records (COMTRADE and others) and plots protection
characteristics.

The original is a 32-bit Windows MFC application with an Office-2007 ribbon UI.
This project reverse-engineers both its analysis engine **and its user
interface** and reimplements them as portable Rust that builds and runs the same
on Linux, Windows and macOS.

![CASTOR: the demo record with three visors, the ribbon and the diagram panes](docs/screenshot.png)


## Behaviour proven by decompilation

The goal is **behavioural identity with the original, proven against its
decompiled code**, not a look-alike built from screenshots. Every engine *and*
the whole UI layer were reversed with REA + Ghidra and reconciled; the record
is `docs/original/` (addresses, what was read, what we do,
what is still not determined), with distilled behavioural specs in
`docs/original/specs/` (UI behaviour, views, ОМП, file formats, computed
channels).

- **UI inventory**: `tools/msgmaps.py` lists every MFC message map of
  the original's executable (34 maps, ~350 handlers); each handler's behaviour was then
  decompiled — click regions, selection rules, enable/check (CMDUI) rules,
  wheel and key handling, painting.
- **Window**: record tabs, diagram **docking panes** beside the
  always-visible oscillogram (vector | R/X | differential tab group,
  frequency below), the merge bar, a status bar with a field per shown
  visor. Its looks are CASTOR's own since 0.8.0 (see below); the behaviour
  is the original's.
- **Oscillogram view**: sample-indexed power-of-two zoom anchored on визир 1,
  per-channel min..max scaling, every sample drawn,
  five визиры placed on press and dragged when grabbed (no drag-to-pan), the
  original's wheel modifiers / keys / cursor shapes, time ruler and Δt band,
  stats panel fitted to the names, channel selection driving the context
  menus (by click region) and per-channel commands, three comment kinds,
  rectangle vertical zoom, merging oscillograms with three synchronisations.
- **Dialogs**: Каналы, Коэффициенты, file parameters, program settings,
  Проводник (modal finder), comment and colour dialogs.

**The look is CASTOR's own** (milestone 0.8.0): the maintainer's layout, with
its own title bar and a one-row ribbon, one flat light style, Inter and Roboto
Mono, our own icon set, and the graph and the diagrams scaled with the display.
The interface is in Ukrainian and English from editable language files
(`languages/` in the settings folder; a template is written on first run), and
more languages can be added from it. Every deliberate difference from the
original is listed in [`docs/IMPROVEMENTS.md`](docs/IMPROVEMENTS.md).

## What the tool does

A relay engineer picks a **device block** (e.g. a line-protection block), sees its
**protection characteristics** (distance protection ДЗ, differential ДЗТ/ДТО,
loss-of-field, out-of-step, power-direction РНМ, universal shapes…), edits the
**settings (уставки)**, and the **operate (срабатывание)** and **reset (возврат)**
boundaries are plotted live in the impedance (R–jX) or differential (Id–Ibrake)
plane. The full characteristic library (17 blocks, 62 characteristics) ships with
the app and is the original's own characteristic data file, so it is useful out of
the box. A different/updated `.fvb` file can be loaded via **File → Characteristics library .fvb…**.

## Download

Prebuilt binaries for Linux (x86_64), Windows (x86_64) and macOS (one
universal binary for Apple Silicon and Intel) are attached to each
[release](https://github.com/dmytrobsp/fastview-rea/releases); every push to
`main` also leaves them as CI artifacts. Each download is one archive with
the program, this README and the licences directly inside (no folders). CI
artifacts are zips made by GitHub, which drop the executable bit: on Linux /
macOS run `chmod +x castor` after unpacking one (release archives keep it).
On Linux the app needs GTK 3 (file dialogs) and a Wayland or X11 session.

## How it was reverse-engineered

Tooling: **REA** (Reverse Engineer Anything) driving **Ghidra 12.1.3** for native
decompilation, plus `7z`/`iconv` for the installer. Full notes:
[`docs/original/findings.md`](docs/original/findings.md). The scripts that regenerate every
analysis input from your own copy of the program (disassembly, imports,
string table, MFC message maps, RTTI vtables) and the method are in
[`tools/README.md`](tools/README.md). [`index/`](index/README.md) publishes
the factual indexes (message maps, vtables, imports) and a symbol list
naming the functions the notes describe, with a script that loads it into
Ghidra, IDA or rizin / radare2.

1. **Installer** — the original's installer is a custom one with an MSZip
   CAB embedded in its PE resources (`.rsrc/1049/BIN/137`). Extracted with `7z`
   it yields the executable (MFC, MSVC 2013 x86), DLLs (`OscillHelper`,
   `ZipArchive`, …), the help file, and the characteristic library
   (a `.fvb` file, UTF-16 XML).
2. **Data model** — `.fvb` is XML: `blocks → characteristic → parameters / vars /
   geometry`. Every numeric attribute is an expression in a small formula
   language (`tg sin cos sqrt mod` + `^` + arithmetic; angles in **degrees**;
   Cyrillic, case-insensitive identifiers).
3. **Engine confirmation (Ghidra)** — the `.fvb` parser dispatch was confirmed in
   the original's executable; identifiers resolve through a name-keyed map; the renderer
   combines primitives with GDI region booleans (`PathToRegion`/`CombineRgn`),
   i.e. `type=and|or|not` → intersect / union / difference, with operate vs reset
   kept separate (`mode=on|off`).
4. **Validation** — the engine was validated by rendering the shipped library and
   checking the shapes against known relay characteristics (distance polygons,
   mho/sector, differential restraint curves, directional bowtie). See
   `docs/validation/`.

## Features

**Oscillogram** (COMTRADE `.cfg/.dat` ASCII/binary, `.cff`; `.osc` and `.sto` records are not supported):
lanes with the original's geometry, value modes per channel (instantaneous /
RMS / first harmonic), invert / remove-DC / ADC counts reaching every
consumer, channel groups, discrete channels, comments (moment / level line /
area), визиры and status readouts, records loaded on a worker thread.

**Diagrams** (docking panes): circle (characteristics from the
bundled `.fvb` library, impedance loci, R/X pairs), differential, vector,
frequency — each with the original's zoom/pan model (the circle and differential diagrams also zoom to a
right-drag rectangle and pan with the middle button), toolbars and menus.
Several diagrams of one type can be open at once, each with its own settings, and on Windows a diagram can be dragged
out of the main window into a window of its own and back.

**Analysis**: Быстрый анализ as the original's channel generator (symmetric /
zero sequence / impedances / differential currents / formulas) on the
complete Calculator formula language; merging oscillograms (sync by start
time, fault component or pre-fault phase; resampling). The original's ОМП
(fault location) is not part of ours (the maintainer's decision of
2026-12-02; see `docs/IMPROVEMENTS.md`).

## Architecture

```
crates/
  fvb-core/      pure engine, no GUI
    expr.rs        Calculator formula language (tokenizer, grammar, values)
    model.rs parse.rs geom.rs   .fvb library, evaluation, region engine
    comtrade.rs    .cfg/.dat, .cff readers/writers, time stamps
    signal.rs channels.rs analysis.rs quick.rs   channel math, quick analysis
    merge.rs       oscillogram synchronisation and resampling
    views.rs       diagram/readout helpers (scales, SI units, formats)
  fastview-gui/  egui/eframe app
    app.rs         documents, commands, state     main.rs   frame, bars
    ribbon.rs      title bar, ribbon, app menu     theme.rs icons.rs
    i18n/ langs.rs   language files (lang/*.ftl), user languages
    lanes.rs oscgeom.rs chansel.rs comments.rs   oscillogram view
    views.rs diagram.rs diagram_ui.rs popmenu.rs  diagram panes
    diaginst.rs paneid.rs   each diagram's own state, diagram numbers
    views/outside.rs        diagram windows outside the main window
    dialogs.rs chandlg.rs recdlg.rs finder.rs quick_ui.rs merge_ui.rs
    persist.rs     settings (characteristics, View, MRU, language)
tools/           msgmaps.py (message-map inventory), index.py, symbols_export.py, …
index/           factual indexes + symbol list (addresses, ids, names)
```

## Build & run

Requires the Rust toolchain pinned in `rust-toolchain.toml` (rustup installs it on first use).

```bash
# Linux / macOS / Windows (native)
cargo run -p fastview-gui --release

# run the engine tests
cargo test -p fvb-core

# render a characteristic block to a PNG headlessly (no GUI needed)
cargo run -p fvb-core --example render -- 0 line_protection.png

# validate the oscillogram -> impedance-overlay chain headlessly
cargo run -p fvb-core --example render_overlay -- overlay.png

# generate a fresh synthetic COMTRADE fault record
cargo run -p fvb-core --example gen_demo -- my_fault
```

In the app, use **File → Demo oscillogram** to load the bundled fault record,
then the tabs show the waveforms, phasors, symmetric components,
and (on the circle diagram) the impedance trajectory over the zones.

### Windows

The code is cross-platform; build natively on Windows with the same command, or
cross-compile from Linux:

```bash
rustup target add x86_64-pc-windows-gnu
cargo build -p fastview-gui --release --target x86_64-pc-windows-gnu
```

(The GUI hides the console on Windows release builds.)

## Scope & fidelity

What the original does, what ours does and how it was checked is recorded
item by item in [`docs/original/`](docs/original/README.md) (L1–L9.x);
where ours differs on purpose, [`docs/IMPROVEMENTS.md`](docs/IMPROVEMENTS.md)
says why. What is left — known differences, residuals, new work — is in
[GitHub Issues](https://github.com/dmytrobsp/fastview-rea/issues); the
current state is [`docs/PROGRESS.md`](docs/PROGRESS.md). Known gaps include:
native `.sto` reading (no sample file ships) and GDI's exact glyph rendering. Every change
keeps `cargo clippy` warning-free on Linux and the Windows target and
`cargo test --workspace` green (`tools/gates.sh`), including headless tests
of the whole window; CI builds Linux, Windows and macOS.

## Contributing

Enable the repository's hooks once per clone: `git config core.hooksPath
tools/git-hooks`. They run `tools/publish_guard.py`, which keeps the original
program and raw decompilation / disassembly output out of the history; CI
runs the same check. Analysis is published as specs in our own words
(`docs/original/`), as factual indexes (`index/`: addresses, ids and names, no code)
and as tools that regenerate the raw data from your own copy
(`tools/README.md`). How the work is organised — milestones, issues, the
rules for agents — is in [`AGENTS.md`](AGENTS.md) and
[`docs/agents/workflow.md`](docs/agents/workflow.md).

## License

The reconstruction's code is dual-licensed under
[MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.

The program embeds Inter (Regular, SemiBold) and Roboto Mono (Regular, Italic), both under the SIL Open Font
License 1.1 ([assets/fonts/LICENSE-inter.txt](assets/fonts/LICENSE-inter.txt),
[assets/fonts/LICENSE-robotomono.txt](assets/fonts/LICENSE-robotomono.txt)), and DejaVu Sans for the symbols they lack
([assets/fonts/LICENSE-dejavu.txt](assets/fonts/LICENSE-dejavu.txt)); sources and versions are in
[assets/fonts/README.md](assets/fonts/README.md).

The signal maths' sine, cosine and tangent (`crates/fvb-core/src/trig.rs`) are a Rust port of Intel's SSE2 libm routines
for x86, BSD-3-Clause, Copyright (c) 2014, Intel Corporation
([LICENSE-intel-libm.txt](LICENSE-intel-libm.txt)).

## Legal

This is an independent, interoperable reimplementation created from behavioural
analysis for engineers who need to view these characteristics on Linux. It
contains no code of the original. `assets/library.uk.fvb` and `assets/library.en.fvb` are UTF-8 characteristic libraries in the original's `.fvb` format (block and characteristic names translated, each with a stable id), used here as the data the tool reads.
