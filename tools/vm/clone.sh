#!/usr/bin/env bash
# clone.sh: runs of the original and ours in a throwaway Windows clone of
# testbox (`instance new --desktop windows`), instead of a shared VM.
#
#   clone.sh new                 start a clone and prepare it (below); prints its name
#   clone.sh run o|u "<keys>" [record]
#                                drive.ps1 in the clone: the original (o) or ours (u),
#                                maximised first (not with FV_NOMAX=1), with
#                                records\<record> (WIN_1999.cfg, "-" for none); FV_FRESH=1
#                                first drops its saved state (a first run);
#                                every SHOT named in the keys lands in $FV_SHOTS
#   clone.sh push SRC DST | pull SRC DST | exec CMD... | desk CMD... | shot OUT.png
#                                `run` exits non-zero when the program died or showed no window (3) or did not finish
#                                (124); `exec` and `desk` exit with the guest command's code
#   clone.sh ours                push a fresh ours (after a rebuild); an exe already there with the
#                                same SHA-256 is not pushed again (FV_FORCE=1 pushes anyway)
#   clone.sh rm                  remove the clone
#
# The clone's disk is a small overlay in the host's RAM (cap in testbox's boxes.json, 4 GB;
# past it the tool removes the clone): every step prints "overlay: X GB of Y GB" on stderr,
# with a warning from 60 % of the cap. A file pulled from out\ or harness\shots\ is deleted in
# the clone right after the pull (FV_KEEP=1 keeps it), OneDrive is stopped at the start and
# before each run, ours is pushed once. The logic is in cloneutil.py (tested).
#
# Preparing: the original from your own copy (FV_ORIG, default extracted/stage1:
# its files, the English resource DLL moved to eng\ so the UI is Russian), the
# VC++ 2013 x86 runtime from it, ru-RU as system locale and Format (the
# original narrows names through the thread code page) and one restart, the
# records (FV_RECORDS, default ~/Downloads: BINARY, DOC_1999, WIN_1999), this
# folder as harness\, and ours (target/x86_64-pc-windows-gnu/release). Layout
# in the guest: C:\Users\tbuser\fv-test\{FastView5,harness,records,out,ours}.
# The clone's name and id are kept in FV_CLONE (0600); the id is the key to
# the clone, so it is never printed. Parallel agents: one FV_CLONE file each
# (and FV_PURPOSE to say whose clone it is); a worktree finds the original in
# the main checkout's extracted/.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
repo=$(cd "$here/../.." && pwd)
TB=(python3 "$HOME/projects/testbox/tb.py")
state=${FV_CLONE:-$HOME/.cache/fastview-rea/clone}
# The main checkout (a worktree has no extracted/): beside the common .git.
main=$(dirname "$(git -C "$repo" rev-parse --path-format=absolute --git-common-dir)")
orig=${FV_ORIG:-$main/extracted/stage1}
records=${FV_RECORDS:-$HOME/Downloads}
shots=${FV_SHOTS:-$PWD}
ours=$repo/target/x86_64-pc-windows-gnu/release/castor.exe
G='C:\Users\tbuser\fv-test'

load() {
    [ -f "$state" ] || { echo "no clone (run: clone.sh new)" >&2; exit 2; }
    read -r name id <"$state"
}
tb_exec() { "${TB[@]}" instance exec "$name" "$id" -- "$@"; }
tb_desk() { "${TB[@]}" instance exec --desktop "$name" "$id" -- "$@"; }
tb_push() { "${TB[@]}" instance push "$name" "$id" "$1" "$2"; }
cu() { python3 -I "$here/cloneutil.py" "$@"; }
# The overlay's size against its cap (stderr; never fails a step).
overlay() { cu overlay "$id" >&2 || true; }
# A pulled output is deleted in the clone (FV_KEEP=1 keeps it); only out\ and harness\shots\ qualify.
pull_clean() {
    [ -z "${FV_KEEP:-}" ] || return 0
    local cmd
    cmd=$(cu pull-cleanup "$1") || return 0
    tb_exec "$cmd" >/dev/null 2>&1 || echo "clone: could not delete $1 after the pull" >&2
}
# OneDrive fills the overlay with its sync work: stopped when it runs (no setting is changed).
stop_onedrive() { tb_exec 'taskkill /f /im OneDrive.exe' >/dev/null 2>&1 || true; }

# The guest answers ssh and its desktop (explorer) is up again.
wait_desktop() {
    local t
    for t in $(seq 1 60); do
        if tb_exec 'tasklist /fi "imagename eq explorer.exe" /nh' 2>/dev/null | grep -qi explorer; then return 0; fi
        sleep 5
    done
    echo "clone: no desktop after the restart" >&2; exit 5
}

push_ours() {
    [ -f "$ours" ] || { echo "no $ours (cargo build -p fastview-gui --release --target x86_64-pc-windows-gnu)" >&2; exit 2; }
    local h
    h=$(cu sha256 "$ours")
    # The skip trusts the clone's own file, not the host's mark: the hash of what is there now.
    local there=""
    if [ -z "${FV_FORCE:-}" ]; then
        there=$(tb_exec "certutil -hashfile $G\\ours\\castor.exe SHA256" 2>/dev/null </dev/null |
            tr -d ' \r' | grep -iE '^[0-9a-f]{64}$' | head -1 | tr 'A-F' 'a-f' || true)
    fi
    if [ -n "$there" ] && [ "$there" = "$h" ]; then
        echo "ours: unchanged (sha256 ${h:0:12}), not pushed again" >&2
        return 0
    fi
    tb_push "$ours" "$G\\ours\\castor.exe"
}

case ${1:-} in
new)
    [ ! -f "$state" ] || { echo "a clone is already recorded in $state (clone.sh rm first)" >&2; exit 2; }
    [ -f "$orig/FastView.exe" ] && [ -f "$orig/vcredist_vs13_x86.exe" ] || { echo "no original in $orig (FV_ORIG)" >&2; exit 2; }
    out=$("${TB[@]}" instance new --desktop windows --purpose "${FV_PURPOSE:-fastview-rea: runs of the original and ours}" --wait 30m)
    name=$(printf '%s\n' "$out" | sed -n 's/^instance \([^ ]*\) id=\([^ ]*\) .*/\1/p')
    id=$(printf '%s\n' "$out" | sed -n 's/^instance \([^ ]*\) id=\([^ ]*\) .*/\2/p')
    [ -n "$name" ] && [ -n "$id" ] || { echo "clone: instance new said: $out" >&2; exit 5; }
    mkdir -p "$(dirname "$state")"; (umask 077; printf '%s %s\n' "$name" "$id" >"$state")
    echo "clone $name: preparing"
    stop_onedrive
    tb_exec "mkdir $G\\FastView5\\eng $G\\records $G\\out $G\\ours $G\\harness\\shots"
    for f in "$orig"/*; do
        case $(basename "$f") in
        FastView_ResEng.dll) tb_push "$f" "$G\\FastView5\\eng\\FastView_ResEng.dll" ;;
        *) tb_push "$f" "$G\\FastView5\\$(basename "$f")" ;;
        esac
    done
    overlay
    tb_exec "$G\\FastView5\\vcredist_vs13_x86.exe /install /quiet /norestart"
    overlay
    for r in BINARY DOC_1999 WIN_1999; do
        for e in cfg dat; do tb_push "$records/$r.$e" "$G\\records\\$r.$e"; done
    done
    for f in "$here"/*.ps1; do tb_push "$f" "$G\\harness\\$(basename "$f")"; done
    push_ours
    overlay
    tb_exec 'powershell -NoProfile -Command "Set-WinSystemLocale ru-RU; Set-Culture ru-RU"'
    tb_exec 'shutdown /r /t 0' || true
    sleep 20
    wait_desktop
    stop_onedrive
    tb_exec 'powershell -NoProfile -Command "(Get-WinSystemLocale).Name; (Get-Culture).Name"'
    overlay
    echo "clone $name: ready"
    ;;
run)
    load
    who=$2; keys=$3; rec=${4:-WIN_1999.cfg}
    H="$G\\harness"
    open="-Open $G\\records\\$rec"; [ "$rec" != - ] || open=""
    [ -n "${FV_NOMAX:-}" ] || keys="% ;x;;$keys"
    tb_exec "powershell -NoProfile -ExecutionPolicy Bypass -File $H\\cleanup.ps1" >/dev/null 2>&1 || true
    stop_onedrive
    if [ "$who" = o ]; then exe="$G\\FastView5\\FastView.exe"; extra=""; else exe="$G\\ours\\castor.exe"; extra="-Soft"; fi
    if [ -n "${FV_FRESH:-}" ]; then
        if [ "$who" = o ]; then
            tb_exec 'powershell -NoProfile -Command "Get-ChildItem HKCU:\Software | Get-ChildItem | Where-Object PSChildName -like *FastView | Remove-Item -Recurse"'
        else
            tb_exec 'if exist "%APPDATA%\fastview-rea" rmdir /s /q "%APPDATA%\fastview-rea" & if exist "%APPDATA%\castor" rmdir /s /q "%APPDATA%\castor"'
        fi
    fi
    # drive.ps1's exit code is the run's: 3 = the program died or showed no window before the first key (nothing was
    # sent), 124 = it did not finish in time. The log is shown and the shots pulled first, then the code is returned.
    rc=0
    out=$(tb_exec "powershell -NoProfile -ExecutionPolicy Bypass -File $H\\drive.ps1 -Exe $exe $open $extra -Keys \"$keys\"" 2>&1) || rc=$?
    printf '%s\n' "$out" | { grep -v '^step' || true; } | tail -3
    for s in $(printf '%s' "$keys" | grep -o 'SHOT [^;]*' | cut -d' ' -f2); do
        # After a failed run a shot may not exist: what is there is still pulled, the failure stays the answer.
        if "${TB[@]}" instance pull "$name" "$id" "$H\\shots\\$s" "$shots/$s"; then pull_clean "$H\\shots\\$s"; elif [ "$rc" -eq 0 ]; then exit 1; fi
    done
    overlay
    if [ "$rc" -ne 0 ]; then
        echo "clone.sh run $who: failed in the clone (code $rc; 3 = the program died or showed no window, no key was sent; 124 = timeout)" >&2
        # As hyperv.ps1: 3 and 124 as they are, any other failure (testbox's own codes included) is 4.
        case "$rc" in 3|124) exit "$rc" ;; *) exit 4 ;; esac
    fi
    ;;
push) load; tb_push "$2" "$3"; overlay ;;
pull) load; "${TB[@]}" instance pull "$name" "$id" "$2" "$3"; pull_clean "$2"; overlay ;;
exec) load; shift; tb_exec "$@"; overlay ;;
desk) load; shift; rc=0; tb_desk "$@" || rc=$?; overlay; exit "$rc" ;;
shot) load; "${TB[@]}" instance shot "$name" "$id" "$2" ;;
ours) load; push_ours; overlay ;;
rm)
    load
    "${TB[@]}" instance rm "$name" "$id"
    rm -f "${state:?}"
    ;;
*) sed -n '2,13p' "$0" | sed 's/^# \{0,1\}//'; exit 2 ;;
esac
