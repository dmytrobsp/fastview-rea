# CASTOR

**COMTRADE Analysis & Synthesis Tool for Oscillogram Records**

[![CI](https://github.com/dmytrobsp/fastview-rea/actions/workflows/ci.yml/badge.svg)](https://github.com/dmytrobsp/fastview-rea/actions/workflows/ci.yml)

A cross-platform program in Rust (Linux, Windows and macOS) for relay-protection engineers: it
views fault records (COMTRADE), computes and analyses channels, and plots protection characteristics.

![CASTOR: the demo record with two visors and an added time axis, the vector and the circle diagram docked beside it](docs/screenshot.png)

## What it does

**Oscillogram.** Records open in tabs (Ctrl+Tab goes to the next one, a dot marks unsaved changes), each with lanes of analog and discrete channels: per-channel scaling, every
sample drawn, value modes per channel (instantaneous, RMS, first harmonic), invert / remove DC / ADC counts, channel
groups, display limits (the range a channel is drawn in, set for all the selected ones at once), five visors with
their readouts in the status bar (a vertical one jumps to the changes of a selected discrete channel, a horizontal one, if
so chosen, to the peaks of a curve; Alt frees them), comments (a moment, a level line, an area), zoom in time with
Ctrl and the wheel or by a stretch of time selected with Ctrl and the right button, which then fills the whole width, and added time axes that
count from the record's start, the trigger or a visor. Channels and axes are dragged by their names into any order,
several selected ones together, the discrete ones among the analog ones too; a double click on a name renames the channel. Ctrl+A selects the channels of a kind (analog or discrete),
Ctrl+Shift+A those of the selected quantity. Channels can be deleted (the Delete key too), with the ones computed from them or with these left
as they are, and duplicated, each copy shown in a way of its own; the record's own file is not changed by either. Records
load on a worker thread, so the window never waits.

**Diagrams** in docking panes beside the oscillogram: the circle (impedance) diagram with protection characteristics,
impedance loci and R/X pairs; the differential diagram; the vector diagram; the frequency diagram, a chart per channel.
Everything a diagram does is on its toolbar: what it shows, the visors it is read at, its values, the channels' names;
tables beside or below it give the values. The circle and differential diagrams have a panel with their characteristics;
they zoom with Ctrl and the wheel, the buttons under them or a right-drag rectangle, and pan with the wheel or the middle
button; one more button brings all that is drawn into view. Several diagrams of one type can be open at once, each with its own settings; on Windows a diagram can be dragged
out of the main window into a window of its own and back.

**Protection characteristics.** Pick a device block (e.g. a line-protection block) and see its characteristics —
distance protection, differential, loss-of-field, out-of-step, power direction, universal shapes; edit the settings,
and the operate and reset boundaries are plotted live in the impedance (R–jX) or differential (Id–Ibrake) plane. A
library of 17 blocks and 62 characteristics ships with the program, so it is useful out of the box; another `.fvb`
library can be loaded with **File → Characteristics library .fvb…**.

**Analysis.** Quick analysis generates computed channels — symmetric and zero-sequence components, impedances,
differential currents, formulas — in a complete formula language. Two records can be merged, synchronised by start
time, by the fault component or by the pre-fault state, with resampling.

**Saving.** Save writes only the settings beside the record (`.set`); Save as… writes a new oscillogram, with the computed,
pasted and duplicated channels as channels of its own, and the settings that go with it, in the COMTRADE standard (1991, 1999,
2013) and the data format that you choose. The archive (`.zip`) packs a record with its settings and its comment, so that it
opens on another computer as it looks in yours.

**Output.** Print and print preview of the oscillogram and the diagrams, Save as PDF, channels to CSV, the window as a
PNG.

**The interface** is in Ukrainian and English, from editable language files (`languages/` in the settings folder; a
template is written on first run), and more languages can be added from that template; opening the settings reads the
files again, so an edit shows without a restart. The window has its own title bar, a one-row ribbon and one flat light
style, with the Inter and Roboto Mono fonts and its own icon set; the graph and the diagrams scale with the display.

What CASTOR does not do (yet, or on purpose) is in [docs/KNOWN-LIMITS.md](docs/KNOWN-LIMITS.md).

## Formats

- **COMTRADE** records: `.cfg` + `.dat` (ASCII, BINARY, BINARY32, FLOAT32; the 1991, 1999 and 2013 revisions) and
  the single-file `.cff` (2013), read and written, with the `.hdr` and the other sections that come with a record.
  Names are read as UTF-8 or in the Cyrillic code pages (1251, 866, KOI8-R). The rules CASTOR follows at each
  revision are in [docs/comtrade.md](docs/comtrade.md).
- **`.set`** record settings (channel colours, scales and limits, computed channels, added time axes, comments, the
  diagrams), read and written beside a record.
- **`.fvb`** characteristic libraries: XML (UTF-8 or UTF-16) of blocks, characteristics, their parameters and
  geometry, every number an expression in the formula language. The bundled `assets/library.uk.fvb` and
  `assets/library.en.fvb` are such files.
- `.sto` and `.osc` records are not supported ([docs/KNOWN-LIMITS.md](docs/KNOWN-LIMITS.md)).

## Download

Prebuilt binaries for Linux (x86_64), Windows (x86_64) and macOS (one universal binary for Apple Silicon and Intel)
are attached to each [release](https://github.com/dmytrobsp/fastview-rea/releases) (macOS again from the release after
0.9.0, which has none); every push to `main` also leaves them as CI artifacts. Each download is one archive with the
program, this README and the licences directly inside (no folders). CI artifacts are zips made by GitHub, which drop
the executable bit: on Linux / macOS run `chmod +x castor` after unpacking one (release archives keep it). On Linux the
app needs GTK 3 (file dialogs) and a Wayland or X11 session; on Windows (10 or later) it needs nothing
else installed.

## Build & run

Requires the Rust toolchain pinned in `rust-toolchain.toml` (rustup installs it on first use).

```bash
# Linux / macOS / Windows (native)
cargo run -p fastview-gui --release

# run the engine tests
cargo test -p fvb-core

# render a characteristic block to a PNG headlessly (no GUI needed)
cargo run -p fvb-core --example render -- 0 line_protection.png

# render the oscillogram -> impedance-overlay chain headlessly
cargo run -p fvb-core --example render_overlay -- overlay.png

# generate a fresh synthetic COMTRADE fault record
cargo run -p fvb-core --example gen_demo -- my_fault
```

In the app, **File → Demo oscillogram** loads the bundled fault record: the waveforms, phasors, symmetric components,
and (on the circle diagram) the impedance trajectory over the zones. Renders of a few bundled characteristics by the
engine are in [`docs/validation/`](docs/validation/).

### Windows

The code is cross-platform; build natively on Windows with the same command, or cross-compile from Linux:

```bash
rustup target add x86_64-pc-windows-gnu
cargo build -p fastview-gui --release --target x86_64-pc-windows-gnu
```

(The GUI hides the console on Windows release builds.)

## Architecture

```
crates/
  fvb-core/      pure engine, no GUI
    expr.rs        formula language (tokenizer, grammar, values)
    model.rs parse.rs geom.rs   .fvb library, evaluation, region engine
    comtrade.rs    the COMTRADE record, its rules, time stamps
    comtrade/      .cfg/.dat, .cff readers/writers, encodings
    signal.rs channels.rs analysis.rs quick.rs   channel math, quick analysis
    merge.rs       oscillogram synchronisation and resampling
    views.rs       diagram/readout helpers (scales, SI units, formats)
  castor-raster/  painting and printing over egui and a font parser
    scene.rs       a printed page as layers of egui shapes
    raster.rs      the CPU rasteriser      vector.rs   the page as vector drawing calls
  fastview-gui/  egui/eframe app (the executable `castor`)
    app.rs         documents, commands, state     main.rs   frame, bars
    app/groups.rs  the state's groups: last frame, drags, docking, tabs, window chrome, open dialogs
    app/history.rs what an undo leaves alone: the channels made and changed since its step
    ribbon.rs      title bar, ribbon, app menu     theme.rs icons.rs
    i18n/ langs.rs   language files (lang/*.ftl), user languages
    lanes.rs oscgeom.rs chansel.rs comments.rs   oscillogram view
    lanes/         its context menus, input, painting and ruler, what a visor stands on (snapping.rs), and its tests
    snap.rs        the nearest change of a discrete channel, the nearest peak of a curve
    limits.rs limits_dlg.rs selkeys.rs   display limits, selecting channels by kind and quantity
    timeaxis.rs axis_page.rs   the added time axes, the page that adds one
    diagram.rs diagram_ui.rs   the diagrams' model, their printed pages and copied pictures
    diagwin/       the diagram windows: toolbar, drop-down lists, tables, the characteristics' panel, a file per diagram
    popmenu.rs     menus
    diaginst.rs paneid.rs   each diagram's own state, diagram numbers
    views/doc_area.rs       document tab groups     doctabs.rs   the record tabs, Ctrl+Tab
    views/dock_ui.rs        docking of the diagram panes
    views/outside.rs        diagram windows outside the main window
    widgets/       toolkit without the application: dialog window, controls, property grid, scroll bar, tree, text
    widgets/panel/ menus and panels of rows, a submenu as the continuation of its menu, the keys in every menu
    dialogs.rs chandlg.rs recdlg.rs finder.rs quick_ui.rs merge_ui.rs
    persist.rs     settings (characteristics, View, MRU, language)
    window_tests/  tests of the whole window, by area
    testkit.rs     what the tests share: the demo application, input events, the frame driver
tools/           synthetic records, publish guard, Windows clone harness, milestone helper, gates
```

## Quality

The current state and what comes next are in [`docs/PROGRESS.md`](docs/PROGRESS.md); everything still to do is in
[GitHub Issues](https://github.com/dmytrobsp/fastview-rea/issues). Every change keeps `cargo clippy` warning-free on
Linux and the Windows target and `cargo test --workspace` green (`tools/gates.sh`), including headless tests of the
whole window; CI builds and checks Linux and Windows.

## Contributing

Enable the repository's hooks once per clone: `git config core.hooksPath tools/git-hooks`. They run
`tools/publish_guard.py`, which keeps binaries, raw analysis output and unapproved emails out of the history; CI runs
the same check. Tests use synthetic records only (`tools/records/`): records users send never enter the repository.
How the work is organised — milestones, issues, the rules for agents — is in [`AGENTS.md`](AGENTS.md) and
[`docs/agents/workflow.md`](docs/agents/workflow.md).

## License

CASTOR's code is dual-licensed under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.

The program embeds Inter (Regular, SemiBold) and Roboto Mono (Regular, Italic, Bold, Bold Italic), both under the SIL Open Font
License 1.1 ([assets/fonts/LICENSE-inter.txt](assets/fonts/LICENSE-inter.txt),
[assets/fonts/LICENSE-robotomono.txt](assets/fonts/LICENSE-robotomono.txt)), and DejaVu Sans for the symbols they lack
([assets/fonts/LICENSE-dejavu.txt](assets/fonts/LICENSE-dejavu.txt)); sources and versions are in
[assets/fonts/README.md](assets/fonts/README.md).

The signal maths' sine, cosine and tangent (`crates/fvb-core/src/trig.rs`) are a Rust port of Intel's SSE2 libm routines
for x86, BSD-3-Clause, Copyright (c) 2014, Intel Corporation
([LICENSE-intel-libm.txt](LICENSE-intel-libm.txt)).
