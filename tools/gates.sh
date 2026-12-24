#!/usr/bin/env bash
# gates.sh: clippy (the host, and the Windows gnu target when the host is another one; no warnings), a check of the
# program as it ships, the whole test suite, the engine's tests again at the release's optimisation level, the publish
# guard over the history. Prints GATES-OK only when everything passed; logs in target/gates/. Run it as its own command,
# never chained with a commit.
set -euo pipefail
cd "$(dirname "$0")/.."
# The toolchain is pinned in rust-toolchain.toml; a different rustc (RUSTUP_TOOLCHAIN set, say) is only warned about.
pinned=$(sed -n 's/^channel *= *"\(.*\)".*/\1/p' rust-toolchain.toml 2>/dev/null || true)
have=$(rustc --version | awk '{print $2}')
[ -z "$pinned" ] || [ "$pinned" = "$have" ] || echo "warning: rustc $have, but rust-toolchain.toml pins $pinned" >&2
L=target/gates
mkdir -p "$L"
cargo clippy --workspace --all-targets 2>"$L/clippy.log" || { tail -30 "$L/clippy.log"; echo GATES-FAIL clippy; exit 1; }
w=$(grep -c '^warning' "$L/clippy.log" || true)
[ "$w" = 0 ] || { grep -A6 '^warning' "$L/clippy.log" | head -60; echo "GATES-FAIL clippy warnings $w"; exit 1; }
# The program as it ships: clippy --all-targets and the tests build the dev-dependencies too, which turn castor-raster's
# feature `test-support` on, so a production call of a test handle passes them and fails `cargo build` (#489).
cargo check --workspace 2>"$L/check.log" || { tail -30 "$L/check.log"; echo GATES-FAIL check; exit 1; }
w=$(grep -c '^warning' "$L/check.log" || true)
[ "$w" = 0 ] || { grep -A6 '^warning' "$L/check.log" | head -60; echo "GATES-FAIL check warnings $w"; exit 1; }
# The Windows-target pass is a real cross-check only on a host that is not that target; on a Windows (gnu) host it
# would check everything a second time in a separate tree.
host=$(rustc -vV | sed -n 's/^host: *//p')
if [ "$host" != x86_64-pc-windows-gnu ]; then
  cargo clippy -p fastview-gui --all-targets --target x86_64-pc-windows-gnu 2>"$L/clippyw.log" || { tail -30 "$L/clippyw.log"; echo GATES-FAIL clippy-win; exit 1; }
  w=$(grep -c '^warning' "$L/clippyw.log" || true)
  [ "$w" = 0 ] || { grep -A6 '^warning' "$L/clippyw.log" | head -60; echo "GATES-FAIL win clippy warnings $w"; exit 1; }
  cargo check -p fastview-gui --target x86_64-pc-windows-gnu 2>"$L/checkw.log" || { tail -30 "$L/checkw.log"; echo GATES-FAIL check-win; exit 1; }
  w=$(grep -c '^warning' "$L/checkw.log" || true)
  [ "$w" = 0 ] || { grep -A6 '^warning' "$L/checkw.log" | head -60; echo "GATES-FAIL win check warnings $w"; exit 1; }
fi
cargo test --workspace >"$L/test.log" 2>&1 || { grep -E '^error|FAILED|panicked' "$L/test.log" | head -40 || true; echo GATES-FAIL tests; exit 1; }
if grep -qE '^error|FAILED' "$L/test.log"; then grep -E '^error|FAILED' "$L/test.log" | head; echo GATES-FAIL tests; exit 1; fi
passed=$(grep -o '[0-9]* passed' "$L/test.log" | awk '{s+=$1} END {print s}')
# The engine once more as the release builds it (opt-level 3): a result that depends on the optimisation shows here (#500).
cargo test -p fvb-core --release >"$L/test-release.log" 2>&1 || { grep -E '^error|FAILED|panicked' "$L/test-release.log" | head -40 || true; echo GATES-FAIL engine tests --release; exit 1; }
python3 -I tools/publish_guard.py --all >/dev/null || { echo GATES-FAIL guard; exit 1; }
# A conflict marker left by a merge passes every other check (it did once, in a Markdown file).
if git grep -nE '^(<<<<<<<|\|\|\|\|\|\|\||>>>>>>>)( |$)|^=======$' -- . >"$L/markers.log"; then head "$L/markers.log"; echo GATES-FAIL conflict-markers; exit 1; fi
echo "tests passed: $passed"
echo GATES-OK
