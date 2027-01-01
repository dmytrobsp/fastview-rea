#!/usr/bin/env python3
"""Whether a Windows program needs DLLs of the C / C++ runtime. The published one must not: a clean Windows has no
VCRUNTIME140.dll and does not start a program that needs it (#612).

    python3 -I tools/exe_runtime.py castor.exe

Reads the import table and the delay-load table of a PE file. Prints every DLL and exits 1 when one belongs to the
Visual C++ runtime (VCRUNTIME*, MSVCP*, MSVCR*, CONCRT*, VCOMP*) or to the universal C runtime (api-ms-win-crt-*, ucrtbase),
2 when the file cannot be read as a PE file. The universal runtime is a part of Windows 10 and later, so a MinGW build, which
needs that one alone, starts all the same; in an MSVC build it shows that the runtime was not linked in.
"""
import re
import struct
import sys

RUNTIME = re.compile(r"(vcruntime|msvcp|msvcr\d|concrt|vcomp|ucrtbase|api-ms-win-crt-)", re.IGNORECASE)


class NotPE(ValueError):
    pass


def imports(data: bytes) -> list[str]:
    """The names of the DLLs `data`, a PE file, imports, those it loads late too."""
    def at(fmt: str, offset: int) -> tuple:
        if offset < 0 or offset + struct.calcsize(fmt) > len(data):
            raise NotPE(f"the file ends before {offset:#x}")
        return struct.unpack_from(fmt, data, offset)

    if data[:2] != b"MZ":
        raise NotPE("no MZ header")
    pe, = at("<I", 0x3C)
    if data[pe:pe + 4] != b"PE\0\0":
        raise NotPE("no PE header")
    count, = at("<H", pe + 6)
    size, = at("<H", pe + 20)
    optional = pe + 24
    magic, = at("<H", optional)
    if magic not in (0x10B, 0x20B):
        raise NotPE(f"an optional header of the kind {magic:#x}")
    wide = magic == 0x20B
    base, = at("<Q", optional + 24) if wide else at("<I", optional + 28)
    tables = optional + (112 if wide else 96)
    number, = at("<I", tables - 4)
    sections = [at("<IIII", optional + size + 40 * k + 8) for k in range(count)]

    def offset(rva: int) -> int:
        for virtual_size, virtual, raw_size, raw in sections:
            if virtual <= rva < virtual + max(virtual_size, raw_size):
                return raw + rva - virtual
        raise NotPE(f"no section holds {rva:#x}")

    def name(rva: int) -> str:
        start = offset(rva)
        end = data.find(b"\0", start)
        if end < 0:
            raise NotPE("a name without an end")
        return data[start:end].decode("ascii", "replace")

    found = []
    # The directory, the size of an entry, the place of the name in it.
    for directory, entry, place in ((1, 20, 12), (13, 32, 4)):
        if directory >= number:
            continue
        table, _ = at("<II", tables + 8 * directory)
        if table == 0:
            continue
        row = offset(table)
        while (rva := at("<I", row + place)[0]) != 0:
            # An old late-load table has addresses instead of places in the image.
            late = directory == 13 and not at("<I", row)[0] & 1
            found.append(name(rva - base if late else rva))
            row += entry
    if not found:
        raise NotPE("no imports")
    return found


def runtime(names: list[str]) -> list[str]:
    return [n for n in names if RUNTIME.match(n)]


def main(args: list[str]) -> int:
    if len(args) != 1:
        print(__doc__, file=sys.stderr)
        return 2
    try:
        with open(args[0], "rb") as f:
            names = imports(f.read())
    except (OSError, NotPE) as e:
        print(f"{args[0]}: {e}", file=sys.stderr)
        return 2
    print("\n".join(sorted(names, key=str.lower)))
    bad = runtime(names)
    if bad:
        print(f"{args[0]} needs the C runtime's DLLs: {', '.join(bad)}", file=sys.stderr)
        return 1
    print("no C runtime among them")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
