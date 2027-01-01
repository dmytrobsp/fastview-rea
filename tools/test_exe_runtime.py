"""Tests of exe_runtime.py, over PE files made here."""
import contextlib
import io
import os
import struct
import sys
import tempfile
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import exe_runtime  # noqa: E402

RVA, RAW, BASE = 0x1000, 0x400, 0x40_0000


def pe(names, late=(), wide=True, addresses=False):
    """A PE file whose one section holds the import table of `names` and the late-load one of `late`, as addresses in an
    old one."""
    tables = 20 * (len(names) + 1)
    end = tables + 32 * (len(late) + 1)
    section, texts = bytearray(end), bytearray()

    def text(name):
        rva = RVA + end + len(texts)
        texts.extend(name.encode() + b"\0")
        return rva

    for k, n in enumerate(names):
        struct.pack_into("<I", section, 20 * k + 12, text(n))
    for k, n in enumerate(late):
        struct.pack_into("<II", section, tables + 32 * k, 0 if addresses else 1, text(n) + (BASE if addresses else 0))
    section += texts
    directories = [(0, 0)] * 16
    directories[1] = (RVA, tables) if names else (0, 0)
    directories[13] = (RVA + tables, 32 * (len(late) + 1)) if late else (0, 0)
    head = bytearray(112 if wide else 96)
    struct.pack_into("<H", head, 0, 0x20B if wide else 0x10B)
    struct.pack_into("<Q" if wide else "<I", head, 24 if wide else 28, BASE)
    struct.pack_into("<I", head, len(head) - 4, 16)
    optional = bytes(head) + b"".join(struct.pack("<II", *d) for d in directories)
    out = bytearray(b"MZ".ljust(0x3C, b"\0") + struct.pack("<I", 0x40))
    out += b"PE\0\0" + struct.pack("<HHIIIHH", 0x8664, 1, 0, 0, 0, len(optional), 0) + optional
    out += b".rdata\0\0" + struct.pack("<IIII", len(section), RVA, len(section), RAW) + bytes(16)
    return bytes(out.ljust(RAW, b"\0") + section)


class Imports(unittest.TestCase):
    def test_every_name_is_read(self):
        for wide in (True, False):
            for addresses in (True, False):
                data = pe(["KERNEL32.dll", "user32.dll"], ["d2d1.dll"], wide, addresses and not wide)
                self.assertEqual(exe_runtime.imports(data), ["KERNEL32.dll", "user32.dll", "d2d1.dll"])

    def test_the_runtimes_dlls_are_found(self):
        bad = ["VCRUNTIME140.dll", "vcruntime140_1.dll", "MSVCP140.dll", "msvcr120.dll", "ucrtbase.dll", "api-ms-win-crt-heap-l1-1-0.dll"]
        good = ["KERNEL32.dll", "api-ms-win-core-synch-l1-2-0.dll", "msvfw32.dll", "ntdll.dll"]
        self.assertEqual(exe_runtime.runtime(exe_runtime.imports(pe(good + bad))), bad)
        self.assertEqual(exe_runtime.runtime(exe_runtime.imports(pe(good, bad))), bad, "loaded late")

    def test_what_is_no_whole_program_is_refused(self):
        whole = pe(["KERNEL32.dll"])
        for data in (b"", b"MZ", b"\x7fELF" + bytes(100), whole[:0x100], whole[:RAW], pe([])):
            with self.assertRaises(exe_runtime.NotPE):
                exe_runtime.imports(data)

    def test_the_exit_code(self):
        with tempfile.TemporaryDirectory() as d:
            path = os.path.join(d, "a.exe")
            for data, code in ((pe(["KERNEL32.dll"]), 0), (pe(["KERNEL32.dll", "VCRUNTIME140.dll"]), 1), (b"text", 2)):
                with open(path, "wb") as f:
                    f.write(data)
                with contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
                    self.assertEqual(exe_runtime.main([path]), code)


if __name__ == "__main__":
    unittest.main()
