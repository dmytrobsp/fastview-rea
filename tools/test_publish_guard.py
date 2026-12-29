"""Tests of tools/publish_guard.py: python3 -I -m unittest discover -s tools -p 'test_publish_guard.py'

The dropped names are not spelled here either: each test word is written with every character one code point up
(`up`), and `down` turns it back at run time.
"""
import os
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent))
import publish_guard as pg  # noqa: E402


def down(s):
    return "".join(chr(ord(c) - 1) for c in s)


# The program (two spellings of case), the company (Cyrillic, Ukrainian, three Latin transliterations), its web
# domain and its short Cyrillic prefix.
PROGRAM = down("gbtuwjfx")
PROGRAM_CASED = down("GbtuWjfx")
COMPANY_RU = down("Нжцбопуспойлб")
COMPANY_UK = down("Нжцбопуспоїлб")
COMPANY_LAT = [down("Nfdibopuspojlb"), down("Nflibopuspojlb"), down("Nfibopuspojlb")]
DOMAIN = down("nusfmf") + ".ru"
PREFIX = down("ОУЧ")


class Names(unittest.TestCase):
    def test_every_name_is_caught(self):
        lines = [
            PROGRAM, PROGRAM_CASED, f"the {PROGRAM_CASED} viewer", f"{PROGRAM_CASED}.exe", f"C{PROGRAM_CASED}App",
            f"{PROGRAM_CASED}5", f"{PROGRAM_CASED} 5.2", f"{PROGRAM.upper()}", f"«{PROGRAM_CASED}»",
            COMPANY_RU, COMPANY_UK, f"{PREFIX} «{COMPANY_RU}»", *COMPANY_LAT,
            f"see https://{DOMAIN}/", PREFIX, PREFIX.lower(), f"{PREFIX}-центр",
            f"{PROGRAM}-original", f"{PROGRAM}-rea-x".replace("-rea", "-reb"), f"x{PROGRAM}-rea",
        ]
        for line in lines:
            with self.subTest(line=line.encode("unicode_escape")):
                self.assertTrue(pg.has_name(line))

    def test_clean_lines_pass(self):
        lines = [
            "", "CASTOR reads COMTRADE records", "a fast view of the record", "Restore the original size",
            f"https://github.com/dmytrobsp/{PROGRAM}-rea/issues", f"{PROGRAM_CASED}-REA 0.7.3",
            f"cargo build -p {PROGRAM}-gui --release", f"crates/{PROGRAM}-gui/src/main.rs", f"use {PROGRAM}_gui::app;",
            rf"%USERPROFILE%\{PROGRAM}-vm\clones", f"{PROGRAM}-rea-scratch", "Хантця", "інтц", "антцевий",
            "Механіка, тронна зала", "mtr ele",
        ]
        for line in lines:
            with self.subTest(line=line.encode("unicode_escape")):
                self.assertFalse(pg.has_name(line))

    def test_the_program_split_in_two_words(self):
        a, b = PROGRAM_CASED[:4], PROGRAM_CASED[4:]
        for line in [f"{a}-{b}", f"{a.lower()}_{b.lower()}", f"{a.upper()}-{b.upper()}", f"the {a} {b} viewer",
                     f"{a.upper()} {b.upper()}", f"{a} {b}-REA"]:
            with self.subTest(line=line):
                self.assertTrue(pg.has_name(line))
        for line in [f"a {a.lower()} {b.lower()}", f"{a} {b.lower()} of the record", f"{a.lower()} {b}",
                     f"break{a.lower()}-{b.lower()}er", f"{a}-{b}er", f"{a}--{b}", f"{a}. {b}"]:
            with self.subTest(line=line):
                self.assertFalse(pg.has_name(line))

    def test_the_guard_does_not_spell_a_name(self):
        text = Path(pg.__file__).read_text(encoding="utf-8")
        for line in text.splitlines():
            with self.subTest(line=line[:60]):
                self.assertFalse(pg.has_name(line))

    def test_digest_folds_case_and_width(self):
        self.assertEqual(pg.digest(PROGRAM), pg.digest(PROGRAM_CASED))
        self.assertEqual(pg.digest(PROGRAM), pg.digest("".join(chr(ord(c) + 0xFEE0) for c in PROGRAM)))  # full width
        self.assertIn(pg.digest(PREFIX), pg.NAME_WORDS)

    def test_the_documented_digest_command_works(self):
        r = subprocess.run([sys.executable, "-I", pg.__file__, "--digest", PROGRAM_CASED], capture_output=True,
                           text=True, cwd=Path(pg.__file__).resolve().parent.parent)
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertIn(r.stdout.strip(), pg.NAME_STEMS[len(PROGRAM)])
        self.assertIn("--digest WORD", pg.__doc__)

    def test_check_names_reports_file_and_line_not_text(self):
        diff = "\n".join([
            "diff --git a/a.md b/a.md", "--- a/a.md", "+++ b/a.md", "@@ -3,0 +4,2 @@", "+clean", f"+{COMPANY_RU} here",
            f"diff --git a/{PROGRAM}.txt b/{PROGRAM}.txt", "new file mode 100644", "--- /dev/null", f"+++ b/{PROGRAM}.txt",
            "@@ -0,0 +1 @@", f"+++ {COMPANY_LAT[1]}", "",
        ])
        problems = []
        pg.check_names(diff, "w", problems)
        self.assertEqual(problems, ["w: a dropped name in a.md line 5", f"w: a dropped name in the path {PROGRAM}.txt",
                                    f"w: a dropped name in {PROGRAM}.txt line 1"])
        self.assertNotIn(COMPANY_RU, " ".join(problems))

    def test_a_pure_rename_announces_its_new_path(self):
        diff = "\n".join([f"diff --git a/a.md b/{PROGRAM}.md", "similarity index 100%", "rename from a.md",
                          f"rename to {PROGRAM}.md", "diff --git a/b.md b/c.md", "similarity index 90%",
                          "rename from b.md", "rename to c.md", "--- a/b.md", "+++ b/c.md", "@@ -1 +1 @@", "+x", ""])
        self.assertEqual([(k, p) for k, p, _, _ in pg.diff_items(diff)],
                         [("file", f"{PROGRAM}.md"), ("file", "c.md"), ("line", "c.md")])
        problems = []
        pg.check_names(diff, "w", problems)
        self.assertEqual(problems, [f"w: a dropped name in the path {PROGRAM}.md"])

    def test_a_quoted_rename_and_a_path_with_a_space(self):
        diff = "\n".join([f'diff --git "a/x.md" "b/q\\"{PROGRAM}.md"', "similarity index 100%", "rename from x.md",
                          f'rename to "q\\"{PROGRAM}.md"', "diff --git a/a b.md b/a b.md", "--- a/a b.md\t",
                          "+++ b/a b.md\t", "@@ -1 +1 @@", f"+{PREFIX}", ""])
        problems = []
        pg.check_names(diff, "w", problems)
        self.assertEqual(problems, [f'w: a dropped name in the path q"{PROGRAM}.md', "w: a dropped name in a b.md line 1"])

    def test_quoted_paths_are_unquoted(self):
        self.assertEqual(pg.unquote('"q\\"x\\\\y\\t.md"'), 'q"x\\y\t.md')
        self.assertEqual(pg.unquote('"\\320\\226.md"'), "Ж.md")
        self.assertEqual(pg.unquote("plain.md"), "plain.md")
        name = 'q"' + PROGRAM + '.md'
        quoted = '"b/q\\"' + PROGRAM + '.md"'
        u4 = "undefined" + "4"
        diff = "\n".join([f"diff --git {quoted.replace('b/', 'a/')} {quoted}", "new file mode 100644", "--- /dev/null",
                          f"+++ {quoted}", "@@ -0,0 +1 @@", f"+{u4} x;", ""])
        problems = []
        pg.check_names(diff, "w", problems)
        self.assertEqual(problems, [f"w: a dropped name in the path {name}"])
        problems = []
        pg.check_added_lines(diff, "w", problems)
        self.assertEqual(len(problems), 1)
        self.assertIn("decompiler pseudocode", problems[0])

    def test_bytes_that_are_not_utf8_are_read_as_cp1251_too(self):
        raw = f"x {COMPANY_UK} y".encode("cp1251").decode("utf-8", "surrogateescape")
        self.assertFalse(pg.has_name(raw))
        self.assertTrue(pg.text_has_name(raw))
        self.assertFalse(pg.text_has_name("x чисто y".encode("cp1251").decode("utf-8", "surrogateescape")))
        self.assertTrue(pg.text_has_name(PROGRAM))

    def test_a_deleted_file_is_not_checked(self):
        diff = "\n".join(["diff --git a/x b/x", "deleted file mode 100644", "--- a/x", "+++ /dev/null", "@@ -1 +0,0 @@",
                          f"-{PROGRAM}", ""])
        problems = []
        pg.check_names(diff, "w", problems)
        self.assertEqual(problems, [])


class OtherRules(unittest.TestCase):
    def test_paths(self):
        for path, bad in [("extracted/stage1/a.txt", True), ("dumps/x", True), ("vcr/a", True), ("notes/ui/x.md", True),
                          ("notes/a.log", True), ("a/b.dll", True), ("x.exe", True), ("decomp_x", True),
                          ("my_pseudo.c", True), ("src/main.rs", False), ("notes/plan.md", False)]:
            with self.subTest(path=path):
                problems = []
                pg.check_path(path, 10, "w", problems)
                self.assertEqual(bool(problems), bad)
        problems = []
        pg.check_path("big.bin", pg.MAX_BYTES + 1, "w", problems)
        self.assertEqual(len(problems), 1)

    def test_pseudocode_and_objdump_lines(self):
        u4 = "undefined" + "4"
        dump = "  401000:\t55 8b ec "
        diff = "\n".join(["diff --git a/x.c b/x.c", "--- a/x.c", "+++ b/x.c", "@@ -0,0 +1,3 @@", f"+  {u4} local;",
                          f"+{dump}", "+int clean;", ""])
        problems = []
        pg.check_added_lines(diff, "w", problems)
        self.assertEqual(len(problems), 2)
        self.assertIn("decompiler pseudocode", problems[0])
        self.assertIn("objdump listing", problems[1])
        exempt = diff.replace("x.c", "tools/publish_guard.py")
        problems = []
        pg.check_added_lines(exempt, "w", problems)
        self.assertEqual(problems, [])

    def test_emails(self):
        self.assertTrue(pg.email_ok("noreply@anthropic.com"))
        self.assertTrue(pg.email_ok("1+x@users.noreply.github.com"))
        self.assertFalse(pg.email_ok("someone@example.com"))


def git(cwd, *args):
    return subprocess.run(["git", "-C", str(cwd), *args], capture_output=True, text=True, encoding="utf-8",
                          check=True).stdout.strip()


class History(unittest.TestCase):
    """The names rule over a small repository: lines before the cut-off pass, the net change after it counts."""

    def setUp(self):
        self._tmp = tempfile.TemporaryDirectory()
        self.repo = Path(self._tmp.name)
        git(self.repo, "init", "-q", "-b", "main")
        git(self.repo, "config", "user.name", "test")
        git(self.repo, "config", "user.email", "noreply@anthropic.com")
        git(self.repo, "config", "commit.gpgsign", "false")
        git(self.repo, "config", "core.hooksPath", os.devnull)
        self.write("root.md", f"the first line naming {PROGRAM_CASED}\n")
        self.root = self.commit(f"root, by {COMPANY_LAT[0]}")
        self.write("old.md", f"an old line naming {PROGRAM_CASED}\n")
        self.cut = self.commit(f"before: {PROGRAM_CASED} 5")
        self._cwd = os.getcwd()
        os.chdir(self.repo)
        self._since = mock.patch.object(pg, "NAMES_SINCE", self.cut)
        self._since.start()

    def tearDown(self):
        self._since.stop()
        os.chdir(self._cwd)
        self._tmp.cleanup()

    def write(self, name, text):
        (self.repo / name).write_text(text, encoding="utf-8", newline="\n")

    def commit(self, msg, date=None):
        git(self.repo, "add", "-A")
        env = dict(os.environ, GIT_COMMITTER_DATE=date, GIT_AUTHOR_DATE=date) if date else None
        subprocess.run(["git", "-C", str(self.repo), "commit", "-q", "-m", msg], check=True, capture_output=True, env=env)
        return git(self.repo, "rev-parse", "HEAD")

    def names_since(self, tip="HEAD", start=None):
        problems = []
        pg.check_names_since(tip, start, "t", problems)
        return problems

    def test_history_before_the_cut_off_passes(self):
        self.write("new.md", "clean\n")
        self.commit("clean")
        self.assertEqual(self.names_since(), [])

    def test_a_line_added_after_the_cut_off_fails(self):
        self.write("new.md", f"clean\n{COMPANY_LAT[0]}\n")
        self.commit("bad")
        self.assertEqual(self.names_since(), ["t: a dropped name in new.md line 2"])

    def test_a_changed_old_line_counts_as_added(self):
        self.write("old.md", f"an old line naming {PROGRAM_CASED}, changed\n")
        self.commit("touch")
        self.assertEqual(self.names_since(), ["t: a dropped name in old.md line 1"])

    def test_a_name_added_and_removed_again_passes(self):
        self.write("new.md", f"{DOMAIN}\n")
        bad = self.commit("bad")
        self.write("new.md", "clean\n")
        self.commit("fixed")
        self.assertEqual(self.names_since(), [])
        self.assertEqual(self.names_since(bad), ["t: a dropped name in new.md line 1"])

    def test_range_start_after_the_cut_off_limits_the_diff(self):
        self.write("a.md", f"{PREFIX}\n")
        start = self.commit("bad, already pushed")
        self.write("b.md", "clean\n")
        self.commit("clean")
        self.assertEqual(self.names_since("HEAD", start), [])
        self.assertEqual(self.names_since("HEAD", self.cut), ["t: a dropped name in a.md line 1"])

    def test_a_legacy_encoded_line_is_read_both_ways(self):
        (self.repo / "rec.cfg").write_bytes(f"Подстанция,{COMPANY_RU} рекордер,1999\r\n".encode("cp1251"))
        (self.repo / "ok.cfg").write_bytes("Подстанция,рекордер,1999\r\n".encode("cp1251"))
        self.commit("records")
        self.assertEqual(self.names_since(), ["t: a dropped name in rec.cfg line 1"])

    def test_a_rename_into_a_named_path_fails_everywhere(self):
        git(self.repo, "config", "diff.renames", "false")  # -M must not depend on the user's setting
        self.write("plain.md", "clean\n")
        self.commit("clean")
        git(self.repo, "mv", "plain.md", f"{PROGRAM}.md")
        problems = []
        pg.check_staged(problems)
        self.assertEqual(problems, [f"staged: a dropped name in the path {PROGRAM}.md"])
        self.commit("renamed")
        self.assertEqual(self.names_since(), [f"t: a dropped name in the path {PROGRAM}.md"])
        with mock.patch.object(sys, "argv", ["pg", "--all"]), mock.patch("sys.stderr"):
            self.assertEqual(pg.main(), 1)
        with mock.patch.object(sys, "argv", ["pg", "--range", f"{self.cut}..HEAD"]), mock.patch("sys.stderr"):
            self.assertEqual(pg.main(), 1)

    def test_a_renamed_file_keeps_its_old_lines(self):
        git(self.repo, "config", "diff.renames", "false")
        git(self.repo, "mv", "old.md", "moved.md")
        problems = []
        pg.check_staged(problems)
        self.assertEqual(problems, [])
        self.commit("moved")
        self.assertEqual(self.names_since(), [])

    def test_a_branch_from_an_older_commit_is_checked_for_its_own_changes(self):
        git(self.repo, "checkout", "-q", "-b", "old-based", self.root)
        self.assertEqual(self.names_since(), [])  # an older commit itself: nothing of its own
        self.write("o.md", f"clean\n{COMPANY_LAT[2]}\n")
        self.commit("bad on an old base")
        self.assertEqual(self.names_since(), ["t: a dropped name in o.md line 2"])
        self.assertEqual(self.names_since("HEAD", self.root), ["t: a dropped name in o.md line 2"])
        self.assertEqual(self.names_since("HEAD", "HEAD"), [])

    def test_a_message_written_after_the_cut_off_is_checked(self):
        self.write("m.md", "clean\n")
        bad = self.commit(f"Subject\n\nBody naming {DOMAIN}")
        self.assertEqual(self.names_since(), [f"{bad[:9]}: a dropped name in the commit message, line 3"])
        self.assertEqual(self.names_since("HEAD", "HEAD"), [])

    def test_an_older_commit_merged_later_keeps_its_message(self):
        git(self.repo, "checkout", "-q", "-b", "side", self.root)
        self.write("side.md", "clean\n")
        self.commit(f"side work on {PROGRAM_CASED}", date="2001-01-01T00:00:00")
        git(self.repo, "checkout", "-q", "main")
        git(self.repo, "merge", "-q", "--no-edit", "--allow-unrelated-histories", "side")
        self.assertEqual(self.names_since(), [])

    def test_user_diff_settings_do_not_hide_added_lines(self):
        u4 = "undefined" + "4"
        for n, (key, value) in enumerate([("diff.noprefix", "true"), ("diff.mnemonicPrefix", "true"),
                                          ("diff.external", "false")]):
            with self.subTest(setting=key):
                git(self.repo, "config", key, value)
                f = f"s{n}.md"
                self.write(f, f"{PROGRAM_CASED}\n{u4} x;\n")
                git(self.repo, "add", f)
                problems = []
                pg.check_staged(problems)
                self.assertIn(f"staged: a dropped name in {f} line 1", problems)
                self.assertTrue(any(f"decompiler pseudocode in {f}" in p for p in problems), problems)
                self.commit(f"setting {n}")
                self.assertIn(f"t: a dropped name in {f} line 1", self.names_since())
                problems = []
                pg.check_commits(["-1", "HEAD"], problems)
                self.assertTrue(any(f"decompiler pseudocode in {f}" in p for p in problems), problems)
                git(self.repo, "config", "--unset", key)

    def test_binary_and_empty_files_at_named_paths(self):
        (self.repo / f"{PROGRAM}.png").write_bytes(b"\x89PNG\r\n\x1a\n\x00\x00")
        (self.repo / f"{PROGRAM_CASED}.txt").write_bytes(b"")
        (self.repo / PROGRAM).mkdir()
        (self.repo / PROGRAM / "x.bin").write_bytes(b"\x00\x01\x02")
        git(self.repo, "add", "-A")
        expected = sorted([f"a dropped name in the path {PROGRAM}.png", f"a dropped name in the path {PROGRAM_CASED}.txt",
                           f"a dropped name in the path {PROGRAM}/x.bin"])
        problems = []
        pg.check_staged(problems)
        self.assertEqual(sorted(p.split(": ", 1)[1] for p in problems), expected)
        self.commit("binaries")
        self.assertEqual(sorted(p.split(": ", 1)[1] for p in self.names_since()), expected)

    def test_a_stored_message_is_checked_line_by_line(self):
        self.write("m.md", "clean\n")
        bad = self.commit(f"Subject\n\n#446 drop {PROGRAM}")
        self.assertEqual(self.names_since(), [f"{bad[:9]}: a dropped name in the commit message, line 3"])

    def test_the_hook_honours_core_comment_char(self):
        git(self.repo, "config", "core.commentChar", ";")
        msg = self.repo / "MSG"
        for text, code in [(f"Subject\n; {PROGRAM} in a comment\n", 0), (f"Subject\n# {PROGRAM} kept by git\n", 1),
                           (f"Subject\n; ------------------------ >8 ------------------------\n+{PROGRAM}\n", 0)]:
            with self.subTest(text=text.encode("unicode_escape")):
                msg.write_text(text, encoding="utf-8")
                with mock.patch.object(sys, "argv", ["pg", "--message", str(msg)]), mock.patch("sys.stderr"):
                    self.assertEqual(pg.main(), code)

    def test_the_hook_honours_core_comment_string_and_auto(self):
        msg = self.repo / "MSG"
        for key, value, text, code in [
                ("core.commentString", "//", f"Subject\n// {PROGRAM} in a comment\n", 0),
                ("core.commentString", "//", f"Subject\n; {PROGRAM} kept by git\n", 1),
                ("core.commentChar", "auto", f"Subject\n; {PROGRAM} in a comment\n", 0),
                ("core.commentChar", "auto", f"Subject\n$ {PROGRAM} in a comment\n", 0),
                ("core.commentChar", "auto", f"Subject\nx {PROGRAM} kept by git\n", 1)]:
            with self.subTest(key=key, value=value, text=text.encode("unicode_escape")):
                for k in ("core.commentString", "core.commentChar"):
                    subprocess.run(["git", "-C", str(self.repo), "config", "--unset-all", k], capture_output=True)
                git(self.repo, "config", key, value)
                msg.write_text(text, encoding="utf-8")
                with mock.patch.object(sys, "argv", ["pg", "--message", str(msg)]), mock.patch("sys.stderr"):
                    self.assertEqual(pg.main(), code)

    def test_the_last_of_the_two_comment_keys_wins(self):
        # To git, core.commentChar and core.commentString are one setting: the one set last is in effect.
        msg = self.repo / "MSG"
        for first, last, skipped, kept in [
                (("core.commentString", "//"), ("core.commentChar", ";"), ";", "//"),
                (("core.commentChar", ";"), ("core.commentString", "//"), "//", ";"),
                (("core.commentString", "//"), ("core.commentChar", "auto"), "#", "//"),
                (("core.commentChar", "auto"), ("core.commentString", "//"), "//", "#")]:
            for k in ("core.commentString", "core.commentChar"):
                subprocess.run(["git", "-C", str(self.repo), "config", "--unset-all", k], capture_output=True)
            git(self.repo, "config", *first)
            git(self.repo, "config", *last)
            for prefix, code in [(skipped, 0), (kept, 1)]:
                with self.subTest(first=first, last=last, prefix=prefix):
                    msg.write_text(f"Subject\n{prefix} {PROGRAM}\n", encoding="utf-8")
                    with mock.patch.object(sys, "argv", ["pg", "--message", str(msg)]), mock.patch("sys.stderr"):
                        self.assertEqual(pg.main(), code)

    def test_a_staged_path_that_cannot_be_sized_fails_closed(self):
        self.write("ok.md", "clean\n")
        git(self.repo, "add", "ok.md")
        real = pg.git

        def broken(*args):
            if args[:2] == ("cat-file", "-s"):
                raise UnicodeEncodeError("utf-8", "x", 0, 1, "surrogates not allowed")
            return real(*args)
        problems = []
        with mock.patch.object(pg, "git", broken):
            pg.check_staged(problems)
        self.assertTrue(any("cannot be read here" in p for p in problems), problems)

    def test_a_staged_gitlink_is_skipped_not_reported_as_unreadable(self):
        git(self.repo, "update-index", "--add", "--cacheinfo", "160000," + "1" * 40 + ",sub")
        problems = []
        pg.check_staged(problems)
        self.assertEqual([p for p in problems if "sub" in p], [])

    def test_a_comment_string_keeps_its_blanks(self):
        git(self.repo, "config", "core.commentString", "# ")
        self.assertEqual(pg.comment_chars(), ("# ",))

    def test_the_commit_msg_hook_mode(self):
        msg = self.repo / "MSG"
        cases = [(f"Subject\n\n{PREFIX} text\n", 1), (f"Subject\n# {PROGRAM} in a comment\n", 0),
                 (f"Subject\n# ------------------------ >8 ------------------------\n+{PROGRAM}\n", 0),
                 (f"Subject {COMPANY_RU}\n", 1), ("Subject\n\nclean body\n", 0)]
        for text, code in cases:
            with self.subTest(text=text.encode("unicode_escape")):
                msg.write_bytes(text.encode("cp1251" if COMPANY_RU in text else "utf-8"))
                with mock.patch.object(sys, "argv", ["pg", "--message", str(msg)]), mock.patch("sys.stderr"):
                    self.assertEqual(pg.main(), code)
        hook = (Path(pg.__file__).resolve().parent / "git-hooks" / "commit-msg").read_text(encoding="utf-8")
        self.assertIn('--message "$1"', hook)

    def test_unrelated_history_is_not_checked(self):
        git(self.repo, "checkout", "-q", "--orphan", "other")
        self.write("x.md", f"{PROGRAM}\n")
        self.commit("orphan")
        self.assertEqual(self.names_since(), [])

    def test_staged_lines_are_checked(self):
        self.write("s.md", f"{COMPANY_UK}\n")
        git(self.repo, "add", "s.md")
        problems = []
        pg.check_staged(problems)
        self.assertEqual(problems, ["staged: a dropped name in s.md line 1"])
        self.write("s.md", "clean\n")
        git(self.repo, "add", "s.md")
        problems = []
        pg.check_staged(problems)
        self.assertEqual(problems, [])

    def test_main_range_and_all(self):
        self.write("new.md", f"{PROGRAM_CASED}\n")
        self.commit("bad")
        with mock.patch.object(sys, "argv", ["pg", "--all"]), mock.patch("sys.stderr"):
            self.assertEqual(pg.main(), 1)
        with mock.patch.object(sys, "argv", ["pg", "--range", f"{self.cut}..HEAD"]), mock.patch("sys.stderr"):
            self.assertEqual(pg.main(), 1)
        self.write("new.md", "clean\n")
        self.commit("fixed")
        with mock.patch.object(sys, "argv", ["pg", "--all"]):
            self.assertEqual(pg.main(), 0)


def check_commits_one_by_one(rev_args, problems):
    """The guard's first way of reading history, kept as the reference: a few git processes for each commit. It
    calls the guard's own git, check_path and diff_items, so it cannot see a change in those: the Plumbing tests
    state their findings instead."""
    for c in pg.git("rev-list", *rev_args).split():
        meta = pg.git("show", "-s", "--format=%ae%n%ce%n%B", c)
        a, cm, body = meta.split("\n", 2)
        short = c[:9]
        for who, e in (("author", a), ("committer", cm)):
            if not pg.email_ok(e):
                problems.append(f"{short}: {who} email is not approved")
        for m in pg.EMAIL.finditer(body):
            if not pg.email_ok(m.group(0)):
                problems.append(f"{short}: commit message contains a non-approved email")
        for row in pg.git("diff-tree", "-r", "--root", "--no-commit-id", "--diff-filter=AMR", "-z", c).split("\0:"):
            parts = row.lstrip(":").split("\0")
            if len(parts) >= 2 and parts[0]:
                blob, path = parts[0].split()[3], parts[1]
                size = int(pg.git("cat-file", "-s", blob).strip()) if set(blob) != {"0"} else None
                pg.check_path(path, size, short, problems)
        pg.check_added_lines(pg.git("show", *pg.PATCH, "--format=", "-U0", c), short, problems)


class Commits(unittest.TestCase):
    """check_commits (one pass over the history) finds what the commit-by-commit reading finds, on a repository with
    one commit for each kind of violation."""

    def test_one_pass_equals_commit_by_commit(self):
        with tempfile.TemporaryDirectory() as tmp:
            repo = Path(tmp)
            git(repo, "init", "-q", "-b", "main")
            git(repo, "config", "user.name", "test")
            git(repo, "config", "user.email", "noreply@anthropic.com")
            git(repo, "config", "commit.gpgsign", "false")
            git(repo, "config", "core.hooksPath", os.devnull)

            def commit(msg, files=None, *extra, **env):
                for name, data in (files or {}).items():
                    path = repo / name
                    path.parent.mkdir(parents=True, exist_ok=True)
                    path.write_bytes(data if isinstance(data, bytes) else data.encode("utf-8"))
                git(repo, "add", "-A")
                subprocess.run(["git", "-C", str(repo), "commit", "-q", "--allow-empty", *extra, "-m", msg],
                               check=True, capture_output=True, env=dict(os.environ, **env))

            commit("clean root", {"a.txt": "clean\n"})
            commit("a forbidden path", {"dumps/x.txt": "x\n", "bin/tool.exe": "MZ"})
            commit("an oversized blob", {"big.bin": b"\0" * (pg.MAX_BYTES + 1)})
            commit("a pseudocode line", {"p.c": "int x;\nundefined4 local_8;\n"})
            commit("an objdump line", {"o.txt": "  401000:\t55 48 89 e5\n"})
            commit("a wrong author", {"e.txt": "e\n"}, "--author=Somebody <somebody@example.org>")
            commit("a wrong committer", {"f.txt": "f\n"}, GIT_COMMITTER_EMAIL="somebody@example.org")
            commit("a wrong email, mail me at somebody@example.org", {"g.txt": "g\n"})
            commit(f"a dropped name: {PROGRAM_CASED}", {f"{PROGRAM}.md": f"{PROGRAM_CASED}\n"})
            git(repo, "mv", "p.c", "q.c")
            commit("a rename keeps its lines")
            git(repo, "rm", "-q", "a.txt")
            commit("a deletion")
            commit("an empty commit")
            git(repo, "branch", "side", "HEAD~3")
            git(repo, "switch", "-q", "side")
            commit("on the side", {"side.c": "in_" + "ECX = 1;\n"})
            git(repo, "switch", "-q", "main")
            commit("main moves", {"m.txt": "m\n"})
            git(repo, "merge", "-q", "--no-ff", "-m", "merge side", "side")
            git(repo, "switch", "-q", "-c", "other", "HEAD~1")
            commit("other", {"m.txt": "other\n", "t.txt": "t\n"})
            git(repo, "switch", "-q", "main")
            commit("main edits the same file", {"m.txt": "main\n"})
            subprocess.run(["git", "-C", str(repo), "merge", "-q", "--no-ff", "other"], capture_output=True)
            commit("conflict resolved", {"m.txt": "Ordinal" + "_3(x)\n"})

            cwd = os.getcwd()
            os.chdir(repo)
            try:
                for revs in (["--all"], ["main~4..main"], ["side"]):
                    with self.subTest(revs=revs):
                        old, new = [], []
                        check_commits_one_by_one(revs, old)
                        pg.check_commits(revs, new)
                        self.assertEqual(new, old)
                        if revs == ["--all"]:
                            self.assertGreaterEqual(len(old), 9)
            finally:
                os.chdir(cwd)


class Plumbing(unittest.TestCase):
    """check_commits on repositories built with git's plumbing (odd paths, symlinks, gitlinks, octopus merges, text
    that looks like the guard's own framing). The old commit-by-commit reading is the reference: the one-pass reading
    must give the same findings, and only where the old one skipped or failed it may give more."""

    def setUp(self):
        self._tmp = tempfile.TemporaryDirectory()
        self.repo = Path(self._tmp.name)
        git(self.repo, "init", "-q", "-b", "main")
        git(self.repo, "config", "user.name", "test")
        git(self.repo, "config", "user.email", "noreply@anthropic.com")
        git(self.repo, "config", "commit.gpgsign", "false")
        git(self.repo, "config", "core.hooksPath", os.devnull)
        self._cwd = os.getcwd()
        os.chdir(self.repo)

    def tearDown(self):
        os.chdir(self._cwd)
        self._tmp.cleanup()

    def run_git(self, *args, data=b"", env=None):
        r = subprocess.run(["git", "-C", str(self.repo), *args], input=data, capture_output=True, check=True,
                           env=dict(os.environ, **(env or {})))
        return r.stdout.decode("utf-8", "surrogateescape").strip()

    def blob(self, data):
        return self.run_git("hash-object", "-w", "--stdin", data=data)

    def tree(self, entries):
        """The tree of ENTRIES, {path (bytes, `/` between folders): (mode, id)}."""
        here, sub = [], {}
        for path, (mode, oid) in entries.items():
            head, sep, tail = path.partition(b"/")
            if sep:
                sub.setdefault(head, {})[tail] = (mode, oid)
            else:
                here.append(f"{mode} {'tree' if mode == '040000' else 'commit' if mode == '160000' else 'blob'} "
                            f"{oid}\t".encode() + path + b"\0")
        for head, inner in sub.items():
            here.append(f"040000 tree {self.tree(inner)}\t".encode() + head + b"\0")
        return self.run_git("mktree", "-z", "--missing", data=b"".join(here))

    def commit(self, files, parents=(), msg="c"):
        """A commit with exactly FILES: {bytes path: bytes content, or (mode, id)}."""
        entries = {p: v if isinstance(v, tuple) else ("100644", self.blob(v)) for p, v in files.items()}
        args = ["commit-tree", self.tree(entries), "-m", msg]
        for parent in parents:
            args += ["-p", parent]
        return self.run_git(*args)

    def both(self, revs, **env):
        old, new = [], []
        with mock.patch.dict(os.environ, env):
            check_commits_one_by_one(revs, old)
            pg.check_commits(revs, new)
        return old, new

    def base(self):
        return {b"a.txt": b"clean\n"}

    def test_odd_paths_a_symlink_and_a_big_binary(self):
        files = dict(self.base())
        files.update({
            b"nl\nname.exe": b"x", b"tab\tname.txt": b"x", b'q"uote.txt': b"x", b"\x01lead.exe": b"x",
            b"bad\xff.exe": b"x", b"sub/ok.txt": b"x", b"sp ace.txt": b"x", b"big.bin": b"\0" * (pg.MAX_BYTES + 1),
            b"link": ("120000", self.blob(b"target")),
        })
        c = self.commit(files)
        old, new = self.both([c])
        self.assertEqual(new, old)
        self.assertEqual(len(old), 4, old)  # three `.exe` paths and the big file

    def test_text_that_looks_like_a_header_does_not_hide_lines(self):
        framing = b"a\r\x01" + b"0" * 40 + b"\n+" + b"undefined" + b"4 local_8;\nundefined" + b"4 local_9;\n"
        c = self.commit({**self.base(), b"inj.c": framing, b"inj2.c": b"x\n\x01" + b"0" * 40 + b"\nin_" + b"ECX = 1;\n"})
        old, new = self.both([c])
        self.assertEqual(new, old)
        self.assertGreaterEqual(len(new), 3, new)

    def test_a_path_that_starts_with_a_colon_is_found(self):
        c = self.commit({**self.base(), b":colon.exe": b"x"})
        old, new = self.both([c])
        self.assertTrue(set(old) <= set(new))
        self.assertTrue(any("forbidden path :colon.exe" in p for p in new), new)

    def test_a_gitlink_is_checked_by_path(self):
        c = self.commit({**self.base(), b"extracted/sub": ("160000", "1" * 40)})  # a submodule's commit: not here
        with self.assertRaises(subprocess.CalledProcessError):  # the old reading could not size a gitlink
            check_commits_one_by_one([c], [])
        new = []
        pg.check_commits([c], new)
        self.assertEqual(len(new), 1, new)
        self.assertIn("forbidden path extracted/sub", new[0])
        with mock.patch.dict(os.environ, {"GIT_CONFIG_COUNT": "1", "GIT_CONFIG_KEY_0": "diff.ignoreSubmodules",
                                          "GIT_CONFIG_VALUE_0": "all"}):
            again = []
            pg.check_commits([c], again)
        self.assertEqual(again, new)

    def test_an_octopus_merge(self):
        root = self.commit(self.base())
        sides = [self.commit({**self.base(), f"s{i}.txt".encode(): b"x\n"}, [root]) for i in range(3)]
        merged = {**self.base(), **{f"s{i}.txt".encode(): b"x\n" for i in range(3)}}
        quiet = self.commit(merged, sides)
        old, new = self.both([quiet])
        self.assertEqual((old, new), ([], []))
        # a merge's own files are checked: one that is in none of its parents
        evil = self.commit({**merged, b"evil.exe": b"x", b"big.bin": b"\0" * (pg.MAX_BYTES + 1)}, sides)
        old, new = self.both([evil])
        self.assertEqual(old, [])
        self.assertEqual(len(new), 2, new)
        self.assertTrue(any("evil.exe" in p for p in new) and any("big.bin" in p for p in new), new)

    def test_user_settings_do_not_change_what_is_read(self):
        c1 = self.commit({**self.base(), b"p.c": b"in_" + b"ECX = 1;\n"})
        c2 = self.commit({**self.base(), b"p.c": b"in_" + b"ECX = 1;\n", b"tool.exe": b"x"}, [c1])
        git(self.repo, "update-ref", "refs/heads/main", c2)
        old, new = self.both([c2])
        self.assertEqual(len(old), 2, old)
        for key, value in (("log.showSignature", "true"), ("diff.relative", "true"), ("diff.ignoreSubmodules", "all"),
                           ("diff.renames", "copies"), ("log.showRoot", "false")):
            with self.subTest(setting=key):
                env = {"GIT_CONFIG_COUNT": "1", "GIT_CONFIG_KEY_0": key, "GIT_CONFIG_VALUE_0": value}
                self.assertEqual(self.both([c2], **env)[1], new)

    def test_diff_relative_from_a_subdirectory(self):
        git(self.repo, "checkout", "-q", "--orphan", "w")
        (self.repo / "sub").mkdir()
        (self.repo / "sub" / "x.txt").write_text("x\n")
        (self.repo / "tool.exe").write_bytes(b"x")
        git(self.repo, "add", "-A")
        git(self.repo, "commit", "-q", "-m", "c")
        os.chdir(self.repo / "sub")
        env = {"GIT_CONFIG_COUNT": "1", "GIT_CONFIG_KEY_0": "diff.relative", "GIT_CONFIG_VALUE_0": "true"}
        old, new = self.both(["HEAD"])
        self.assertEqual(len(old), 1, old)
        self.assertEqual(self.both(["HEAD"], **env)[1], new)

    def test_a_signed_commit_with_log_show_signature(self):
        if not shutil.which("ssh-keygen"):
            self.skipTest("no ssh-keygen")
        key = self.repo.parent / (self.repo.name + "-key")
        subprocess.run(["ssh-keygen", "-q", "-t", "ed25519", "-N", "", "-f", str(key)], check=True, capture_output=True)
        signers = self.repo.parent / (self.repo.name + "-signers")
        signers.write_text("noreply@anthropic.com " + Path(str(key) + ".pub").read_text())
        for k, v in (("gpg.format", "ssh"), ("user.signingkey", str(key)), ("gpg.ssh.allowedSignersFile", str(signers))):
            git(self.repo, "config", k, v)
        (self.repo / "p.c").write_text("in_" + "ECX = 1;\n")
        git(self.repo, "add", "-A")
        try:
            git(self.repo, "commit", "-q", "-S", "-m", "signed")
        except subprocess.CalledProcessError:
            self.skipTest("cannot sign here")
        (self.repo / "q.exe").write_bytes(b"x")
        git(self.repo, "add", "-A")
        git(self.repo, "commit", "-q", "-m", "unsigned")
        old, new = self.both(["HEAD"])
        self.assertEqual(len(old), 2, old)
        shown = git(self.repo, "-c", "log.showSignature=true", "log", "-1", "HEAD~1")
        self.assertIn("signature", shown.lower())  # the setting does print a signature check here
        env = {"GIT_CONFIG_COUNT": "1", "GIT_CONFIG_KEY_0": "log.showSignature", "GIT_CONFIG_VALUE_0": "true"}
        self.assertEqual(self.both(["HEAD"], **env)[1], new)  # (the old reading, shifted by the signature text, is not the reference here)
        signed, problems = git(self.repo, "rev-parse", "HEAD~1"), []
        with mock.patch.dict(os.environ, env), mock.patch.object(pg, "NAMES_SINCE", signed):
            pg.check_names_since("HEAD", None, "t", problems)
        self.assertEqual(problems, [])
        # the names rule labels a signed commit's message with that commit
        git(self.repo, "commit", "-q", "-S", "--allow-empty", "-m", PROGRAM)
        named, problems = git(self.repo, "rev-parse", "HEAD"), []
        with mock.patch.dict(os.environ, env), mock.patch.object(pg, "NAMES_SINCE", signed):
            pg.check_names_since("HEAD", None, "t", problems)
        self.assertEqual(problems, [f"{named[:9]}: a dropped name in the commit message, line 1"])

    def test_a_failing_git_names_its_command(self):
        with self.assertRaises(subprocess.CalledProcessError) as caught:
            pg.check_commits(["no-such-revision"], [])
        self.assertEqual(caught.exception.cmd[0], "git")
        self.assertIn("log", caught.exception.cmd)

    def test_added_lines_between_carriage_returns_are_checked(self):
        diff = "diff --git a/x.c b/x.c\n--- a/x.c\n+++ b/x.c\n@@ -0,0 +1,3 @@\n+head\rundefined" + "4 v;\r  401000:\t55 48 89\n"
        problems = []
        pg.check_added_lines(diff, "t", problems)
        self.assertEqual(len(problems), 2, problems)

    def test_a_piece_after_a_carriage_return_that_looks_added_is_read_without_its_plus(self):
        c = self.commit({**self.base(), b"o.txt": b"x\r+  401000:\t55 48 \n"})
        new = []
        pg.check_commits([c], new)
        self.assertEqual(new, [f"{c[:9]}: objdump listing in o.txt: 401000:\t55 48"])

    def test_a_path_that_ends_with_a_carriage_return_is_forbidden_as_without_it(self):
        git(self.repo, "config", "core.protectNTFS", "false")
        for name in (b"x.exe\r", b"x.exe\r\n"):
            with self.subTest(name=name):
                c = self.commit({**self.base(), name: b"x"})
                new = []
                pg.check_commits([c], new)
                self.assertEqual(new, [f"{c[:9]}: forbidden path x.exe\n"])
                git(self.repo, "read-tree", c)
                staged = []
                pg.check_staged(staged)
                self.assertTrue(any("x.exe" in p for p in staged), staged)

    def test_a_message_with_carriage_returns_keeps_its_line_numbers(self):
        root = self.commit(self.base())
        tip = self.commit(self.base(), [root], msg=f"Subject\r\r{PROGRAM}")
        new = []
        with mock.patch.object(pg, "NAMES_SINCE", root):
            pg.check_names_since(tip, None, "t", new)
        self.assertEqual(new, [f"{tip[:9]}: a dropped name in the commit message, line 3"])

    def test_a_blob_git_cannot_size_raises(self):
        with self.assertRaises(RuntimeError):
            pg.blob_sizes(["1" * 40])

    def test_output_out_of_step_raises(self):
        c = self.commit(self.base())
        real = pg.run_log

        def extra_field(cmd):
            out = real(cmd)
            return out + "x\0" if "--raw" not in cmd else out

        def unlisted(cmd):
            out = real(cmd)
            return out + "\x01" + "2" * 40 + "\0" if "--raw" in cmd else out
        for fake in (extra_field, unlisted):
            with self.subTest(fake=fake.__name__), mock.patch.object(pg, "run_log", fake):
                with self.assertRaises(RuntimeError):
                    pg.check_commits([c], [])

    def test_a_stream_that_leaves_commits_out_raises(self):
        c = self.commit({**self.base(), b"x.exe": b"x"})
        real = pg.run_log
        no_raw = mock.patch.object(pg, "run_log", lambda cmd: "" if "--raw" in cmd else real(cmd))
        no_patch = mock.patch.object(pg, "git_stream", lambda cmd: iter(()))
        for name, patched in (("raw", no_raw), ("patch", no_patch)):
            with self.subTest(stream=name), patched:
                with self.assertRaises(RuntimeError):
                    pg.check_commits([c], [])
        with mock.patch.object(pg, "blob_sizes", lambda blobs: {}), self.assertRaises(KeyError):
            pg.check_commits([c], [])

    def test_a_ref_that_moves_between_two_streams_raises(self):
        a = self.commit(self.base())
        b = self.commit({**self.base(), b"x.exe": b"x"}, [a])
        real_log, real_stream = pg.run_log, pg.git_stream

        def move(to):
            git(self.repo, "update-ref", "refs/heads/main", to)

        def moved_before_raw(cmd):
            if "--raw" in cmd:
                move(a)
            return real_log(cmd)

        def moved_before_patch(cmd):
            move(a)
            return real_stream(cmd)
        for name, fake in (("run_log", moved_before_raw), ("git_stream", moved_before_patch)):
            move(b)
            with self.subTest(before=name), mock.patch.object(pg, name, fake):
                with self.assertRaises(RuntimeError):
                    pg.check_commits(["--all"], [])

    def test_commits_that_only_delete_or_change_nothing_are_listed(self):
        a = self.commit({**self.base(), b"b.exe": b"b\n"})
        deletes = self.commit(self.base(), [a])  # deleting a forbidden file is not a finding
        empty = self.commit(self.base(), [deletes])
        new = []
        pg.check_commits(["-2", empty], new)
        self.assertEqual(new, [])

    def test_a_changed_type_is_checked(self):
        a = self.commit({**self.base(), b"big.bin": ("120000", self.blob(b"target")),
                         b"t.exe": ("120000", self.blob(b"target"))})
        b = self.commit({**self.base(), b"big.bin": b"\0" * (pg.MAX_BYTES + 1), b"t.exe": b"x"}, [a])
        new = []
        pg.check_commits(["-1", b], new)
        self.assertEqual(new, [f"{b[:9]}: big.bin is {pg.MAX_BYTES + 1} bytes (limit {pg.MAX_BYTES})",
                               f"{b[:9]}: forbidden path t.exe"])

    def test_an_email_with_a_line_end_inside_is_refused(self):
        tree = self.tree({b"a.txt": ("100644", self.blob(b"clean\n"))})
        who = "t <evil@example.org\r@users.noreply.github.com> 1700000000 +0000"
        c = self.run_git("hash-object", "-t", "commit", "-w", "--stdin", "--literally",
                         data=f"tree {tree}\nauthor {who}\ncommitter {who}\n\nc\n".encode())
        new = []
        pg.check_commits([c], new)
        self.assertEqual(new, [f"{c[:9]}: author email is not approved", f"{c[:9]}: committer email is not approved"])
        self.assertFalse(pg.email_ok("evil@example.org\n@users.noreply.github.com"))

    def test_a_line_only_a_merge_holds_is_read_without_its_columns(self):
        root = self.commit(self.base())
        for parents in (2, 3):
            with self.subTest(parents=parents):
                sides = [self.commit({**self.base(), f"s{i}.txt".encode(): b"x\n"}, [root]) for i in range(parents)]
                merged = {**self.base(), **{f"s{i}.txt".encode(): b"x\n" for i in range(parents)}}
                m = self.commit({**merged, b"new.txt": b"00401000:\t55 48 89 e5\nin_" + b"ECX = 1;\n"}, sides)
                new = []
                pg.check_commits([m, *(f"^{s}" for s in sides)], new)
                self.assertEqual(new, [f"{m[:9]}: objdump listing in new.txt: 00401000:\t55 48 89 e5",
                                       f"{m[:9]}: decompiler pseudocode in new.txt: in_" + "ECX = 1;"])

    def test_a_message_byte_01_does_not_hide_the_rest(self):
        root = self.commit(self.base())
        tip = self.commit(self.base(), [root], msg=f"ok\n\nx\x01y\n{PROGRAM}")
        new = []
        with mock.patch.object(pg, "NAMES_SINCE", root):
            pg.check_names_since(tip, None, "t", new)
        self.assertEqual(new, [f"{tip[:9]}: a dropped name in the commit message, line 4"])

    def settings(self, key, value):
        return mock.patch.dict(os.environ, {"GIT_CONFIG_COUNT": "1", "GIT_CONFIG_KEY_0": key,
                                            "GIT_CONFIG_VALUE_0": value})

    def staged_and_since(self, root):
        """The findings of --staged, then of the names rule for a commit of what is staged."""
        staged, since = [], []
        pg.check_staged(staged)
        git(self.repo, "commit", "-q", "-m", "c")
        with mock.patch.object(pg, "NAMES_SINCE", root):
            pg.check_names_since("HEAD", None, "t", since)
        return staged, since

    def start(self):
        (self.repo / "a.txt").write_text("clean\n")
        git(self.repo, "add", "-A")
        git(self.repo, "commit", "-q", "-m", "root")
        return git(self.repo, "rev-parse", "HEAD")

    def test_diff_relative_does_not_cut_the_staged_and_names_rules(self):
        root = self.start()
        (self.repo / "sub").mkdir()
        (self.repo / "tool.exe").write_bytes(b"x")
        (self.repo / f"{PROGRAM}.png").write_bytes(b"\0\1")
        (self.repo / "n.md").write_text(f"{PROGRAM}\n")
        git(self.repo, "add", "-A")
        os.chdir(self.repo / "sub")
        with self.settings("diff.relative", "true"):
            staged, since = self.staged_and_since(root)
        os.chdir(self.repo)
        names = ["a dropped name in the path " + f"{PROGRAM}.png", "a dropped name in n.md line 1"]
        self.assertEqual(staged, ["staged: forbidden path tool.exe", *(f"staged: {n}" for n in names)])
        self.assertEqual(since, [f"t: {n}" for n in names])

    def test_ignored_submodules_do_not_hide_a_gitlinks_name(self):
        root = self.start()
        git(self.repo, "update-index", "--add", "--cacheinfo", "160000," + "1" * 40 + "," + PROGRAM)
        with self.settings("diff.ignoreSubmodules", "all"):
            staged, since = self.staged_and_since(root)
        self.assertEqual(staged, [f"staged: a dropped name in the path {PROGRAM}"])
        self.assertEqual(since, [f"t: a dropped name in the path {PROGRAM}"])

    def test_a_staged_path_with_a_carriage_return_is_reported_as_unreadable(self):
        git(self.repo, "config", "core.protectNTFS", "false")
        git(self.repo, "update-index", "--add", "--cacheinfo", "100644," + self.blob(b"x") + ",x.txt\r")
        staged = []
        pg.check_staged(staged)
        self.assertEqual(staged, ["staged: the path 'x.txt\\n' cannot be read here (its name has a character this "
                                  "system cannot pass on; rename the file)"])


if __name__ == "__main__":
    unittest.main()
