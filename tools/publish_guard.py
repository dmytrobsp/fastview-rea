#!/usr/bin/env python3
"""Publish guard: keeps third-party binaries, raw decompilation / disassembly
output, dropped names and non-approved identities out of this repository's
history.

  tools/publish_guard.py --staged          what is about to be committed
  tools/publish_guard.py --range A..B      commits about to be pushed
  tools/publish_guard.py --all             the whole history (CI)
  tools/publish_guard.py --message FILE    a commit message (the commit-msg hook)
  tools/publish_guard.py --digest WORD     the hash a new dropped name is held as

Checks
  * author / committer emails and any email in commit messages must be on
    the allowlist (an allowlist, so no other address is ever written here);
  * no third-party binaries, no regenerated dumps, no carved payloads (by
    path), no file over the size limit;
  * no added line that looks like decompiler pseudocode or an objdump
    listing;
  * no dropped name (below) in a line or a path added since NAMES_SINCE, nor
    in a commit message written since.
Wired as git hooks by `git config core.hooksPath tools/git-hooks`; CI runs
`--all`. Exit status 1 with a list of findings when anything is caught.

Dropped names. The names of a program and a company the project no longer
mentions must not come back. They are held only as SHA-256 hashes of the word
in NFKC form, case-folded (`fold` below), so this file does not spell them; a
line is checked by hashing its words (runs of letters). A stem (NAME_STEMS, by
length) matches anywhere inside a word, so every ending and a word glued to
others are caught; a short name (NAME_WORDS) matches a whole word only.
Two words that spell a stem exactly are caught too: joined by a hyphen or
an underscore in any case, by a space when both are capitalised.
OWN_COMPOUNDS are the project's own old names that begin with such a stem
(the word, a hyphen or underscore, the next word): they pass. A new entry's
hash: `python3 -I tools/publish_guard.py --digest WORD`. The rule looks at
the net change since NAMES_SINCE (the last commit before the names were
dropped), or, on a branch made from an older commit, at that branch's own
changes: the history before the cut, and a line added and removed again
within a pushed range, are not its business.
"""
import functools
import hashlib
import io
import re
import subprocess
import sys
import unicodedata

ALLOWED_EMAILS = {
    "dmytrobsp@gmail.com",
    "noreply@anthropic.com",  # Co-Authored-By trailers
    "noreply@github.com",  # merges made on github.com
}
ALLOWED_EMAIL_SUFFIXES = ("@users.noreply.github.com",)

FORBIDDEN_PATHS = [
    r"^extracted/",  # third-party program files, kept locally
    r"^dumps/",  # local analysis dumps
    r"^vcr/",  # carved redistributable payloads
    r"(^|/)notes/ui/",  # resource dumps
    r"^notes/.*\.(txt|json|log)$",  # raw tool output
    r"\.(exe|dll|chm|cab|msi|ocx|sys|pdb|asm)$",
    r"(^|/)decomp[^/]*$",
    r"(^|/)[^/]*pseudo[^/]*\.(c|txt)$",
]
MAX_BYTES = 2_000_000
CONTENT = [
    (r"\bundefined[1248]\b|\bin_ECX\b|\bExceptionList\b|\bpu?Stack_[0-9a-f]+\b|\bOrdinal_\d+\(", "decompiler pseudocode"),
    (r"^\s*[0-9a-f]{6,8}:\t([0-9a-f]{2} )+", "objdump listing"),
]
# The content patterns above would match their own definitions.
CONTENT_EXEMPT = {"tools/publish_guard.py"}
EMAIL = re.compile(r"[\w.+-]+@[\w-]+(\.[\w-]+)+")

NAMES_SINCE = "25f8379814f2defef9c02b3ada221a5b615e824d"
NAME_STEMS = {
    6: {"09b6fcb6059092bffb7d6f7e7143de7c7f5f6e5138d015bd5890f7d93297d80f"},
    8: {"b4e521ac185379f0e2a3e7c1cd4e8c020436777a92691ef2a149866ef02d557c"},
    10: {
        "c6753f8336a07f850f1446734299496dc422dad1548d665effce24832627fde4",
        "26e5566a27f594a352e8516e7a54c599b811f36c867232ce3d86ba27e1d533b0",
    },
    11: {
        "14ed305d7120adf20c77571964531fa39287ab8a25083ef9b6e90b7ac965ab3b",
        "54b24a50f5915cd469ba38f04a758862941a056316e83930af789e1101e6ee7b",
    },
}
NAME_WORDS = {"f3e2ab596247376f7843d309e6541465162d8ae0bf7cbfa287bb8d90ffc5021f"}
OWN_COMPOUNDS = {
    "2f11c94e654da861f68cc95ef133dbfcd54b9817c2e6dc8cad0b6a4cbeb7f0e1",  # the repository's old name
    "372f92af4d74a1b24669c4ebff57ce78e565a1dfd11ccc78740bdb8770a18adf",  # the GUI crate (package name)
    "9c227c19605bbef22b63d2c732065449e5d095d168f9bf4d86c52c7d505ca4c8",  # the GUI crate (Rust identifier)
    "428eb1e53feaf988d4885fc399e4df04d3134bc8982a168c4486dfda5d0a9ce7",  # the Hyper-V harness's root folder
}
# The patch format diff_items reads, whatever the user's diff settings say (diff.noprefix, diff.mnemonicPrefix,
# diff.external, textconv filters): as CI sees it.
PATCH = ("--no-color", "--no-ext-diff", "--no-textconv", "--src-prefix=a/", "--dst-prefix=b/")
# What `git diff` is told (--staged and the names rule), so that diff.relative does not cut its paths to a
# subdirectory and diff.ignoreSubmodules does not hide a gitlink's path.
DIFF_ISOLATION = ("--no-relative", "--ignore-submodules=none")
LETTERS = re.compile(r"[^\W\d_]+")
COMPOUND_TAIL = re.compile(r"([-_])([^\W\d_]+)")
SPLIT_TAIL = re.compile(r"([-_ ])([^\W\d_]+)")
STEMS = set().union(*NAME_STEMS.values())


def fold(word):
    return unicodedata.normalize("NFKC", word).casefold()


def digest(word):
    return hashlib.sha256(fold(word).encode("utf-8")).hexdigest()


@functools.lru_cache(maxsize=1 << 16)
def word_has_name(folded):
    if hashlib.sha256(folded.encode("utf-8")).hexdigest() in NAME_WORDS:
        return True
    for n, hashes in NAME_STEMS.items():
        for i in range(len(folded) - n + 1):
            if hashlib.sha256(folded[i:i + n].encode("utf-8")).hexdigest() in hashes:
                return True
    return False


def is_split_name(first, sep, second):
    """Whether two words joined by SEP spell a stem exactly: joined by a hyphen or an underscore in any case, by a
    space only with both words capitalised (as a name is written; in lower case they are two ordinary words)."""
    if sep == " " and not (first[0].isupper() and second[0].isupper()):
        return False
    return digest(first + second) in STEMS


def has_name(text):
    """Whether TEXT holds a dropped name outside the project's own old names."""
    for m in LETTERS.finditer(text):
        split = SPLIT_TAIL.match(text, m.end())
        if split and is_split_name(m.group(), split.group(1), split.group(2)):
            return True
        w = fold(m.group())
        if not word_has_name(w):
            continue
        tail = COMPOUND_TAIL.match(text, m.end())
        if tail and digest(w + tail.group(1) + tail.group(2)) in OWN_COMPOUNDS:
            continue
        return True
    return False


LEGACY_ENCODING = "cp1251"  # what recorders and older tools often write instead of UTF-8 (COMTRADE .cfg / .hdr)
UNDECODED = re.compile(r"[\udc80-\udcff]")


def text_has_name(text):
    """has_name of TEXT read as UTF-8 and, when some of its bytes are not UTF-8 (kept as surrogates by `git`), also
    read as LEGACY_ENCODING."""
    if has_name(text):
        return True
    if UNDECODED.search(text):
        return has_name(text.encode("utf-8", "surrogateescape").decode(LEGACY_ENCODING, "replace"))
    return False


def git(*args):
    # Paths as they are (not octal-quoted), so a path with letters beyond ASCII is checked like any other. Bytes
    # that are not UTF-8 are kept as surrogates, for text_has_name's second reading. Line ends are not translated: a
    # CR stays in the line it is in (diff_items checks each piece of an added line between CRs).
    return subprocess.run(["git", "-c", "core.quotePath=false", *args], check=True,
                          capture_output=True).stdout.decode("utf-8", "surrogateescape")


def universal(text):
    """TEXT as a text-mode read gives it: CRLF and a lone CR are line ends. For where a CR must not hide a finding
    or move its line number: the end of a path (`x.exe` CR matches `\\.exe$` only so), a staged path, a message."""
    return text.replace("\r\n", "\n").replace("\r", "\n")


def git_ok(*args):
    return subprocess.run(["git", *args], capture_output=True).returncode == 0


def email_ok(e):
    if "\r" in e or "\n" in e:  # `evil@host` CR `@users.noreply.github.com` ends in an allowed suffix
        return False
    e = e.lower()
    return e in ALLOWED_EMAILS or e.endswith(ALLOWED_EMAIL_SUFFIXES)


def check_path(path, size, where, problems):
    shown = universal(path)
    for pat in FORBIDDEN_PATHS:
        if re.search(pat, shown) or re.search(pat, path):
            problems.append(f"{where}: forbidden path {shown}")
            return
    if size is not None and size > MAX_BYTES:
        problems.append(f"{where}: {shown} is {size} bytes (limit {MAX_BYTES})")


GIT_ESCAPES = {"a": 7, "b": 8, "t": 9, "n": 10, "v": 11, "f": 12, "r": 13, '"': 34, "\\": 92}


def unquote(s):
    """A path as git writes it in a diff header: as it is, or C-quoted ("...", backslash escapes, octal bytes) when it
    holds a quote, a backslash or a control character (even with core.quotePath=false)."""
    if len(s) < 2 or s[0] != '"' or s[-1] != '"':
        return s
    body, out, i = s[1:-1], bytearray(), 0
    while i < len(body):
        c = body[i]
        if c == "\\" and re.fullmatch(r"[0-7]{3}", body[i + 1:i + 4]):
            out.append(int(body[i + 1:i + 4], 8) & 0xFF)
            i += 4
        elif c == "\\" and body[i + 1:i + 2] in GIT_ESCAPES:
            out.append(GIT_ESCAPES[body[i + 1]])
            i += 2
        else:
            out += c.encode("utf-8", "surrogateescape")
            i += 1
    return out.decode("utf-8", "surrogateescape")


def diff_items(diff):
    """Walk a `-U0` diff: ("file", path, 0, "") when a file's new side starts (path None for a deleted file), then
    ("line", path, line number, text) for each of its added lines. A `+++` inside a hunk is an added line. A rename or
    copy (`-M` / `-C`) announces its new path in its `rename to` / `copy to` header: a pure one has no `+++` line."""
    path, n, header, columns = None, 0, False, 1
    for line in diff.split("\n"):
        if line.startswith("diff "):
            path, header = None, True
        elif header and (line.startswith("rename to ") or line.startswith("copy to ")):
            path = unquote(line.split(" to ", 1)[1])
            yield "file", path, 0, ""
        elif header and line.startswith("+++ "):
            # git ends a `+++` path holding a space with a tab.
            new = unquote(line[4:][:-1] if line.endswith("\t") else line[4:])
            new = new[2:] if new.startswith("b/") else None
            if new is None or new != path:
                path = new
                yield "file", path, 0, ""
        elif line.startswith("@@"):
            header = False
            columns = max(1, len(line) - len(line.lstrip("@")) - 1)  # a merge's `--cc` hunk: one column per parent
            m = re.match(r"@@ -\S+ \+(\d+)", line)
            n = int(m.group(1)) if m else 0
        elif not header and line.startswith("+"):
            for i, piece in enumerate(line[columns:].split("\r")):  # an old Mac file has CR alone between its lines
                if i and piece.startswith("+"):  # a piece that looks like an added line is read without its `+`
                    piece = piece[1:]
                yield "line", path, n, piece
            n += 1


def check_added_lines(diff, where, problems):
    for kind, path, _, text in diff_items(diff):
        if kind == "line" and path and path not in CONTENT_EXEMPT:
            for pat, what in CONTENT:
                if re.search(pat, text):
                    problems.append(f"{where}: {what} in {path}: {text[:79].strip()}")
                    break


def check_names(diff, where, problems, paths=None):
    """Dropped names in the added lines and the paths of a `-U0` diff. A finding names the file and the line, not
    the line's text (CI logs are public). PATHS, a NUL-separated `--name-only` list, replaces the patch headers as
    the source of the paths: a binary or empty new file has no `+++` header."""
    if paths is not None:
        for path in universal(paths).split("\0"):
            if path and text_has_name(path):
                problems.append(f"{where}: a dropped name in the path {path}")
    for kind, path, n, text in diff_items(diff):
        if not path:
            continue
        if kind == "file" and paths is None and text_has_name(path):
            problems.append(f"{where}: a dropped name in the path {path}")
        elif kind == "line" and text_has_name(text):
            problems.append(f"{where}: a dropped name in {path} line {n}")


def git_out(*args):
    """git's output, or "" when it fails (an unrelated history has no merge base)."""
    r = subprocess.run(["git", *args], capture_output=True, encoding="utf-8", errors="surrogateescape")
    return r.stdout.strip() if r.returncode == 0 else ""


def git_line(*args):
    """git's output without its final newline only (blanks inside or at the ends of a value are kept), or ""."""
    r = subprocess.run(["git", *args], capture_output=True, encoding="utf-8", errors="surrogateescape")
    return r.stdout.rstrip("\r\n") if r.returncode == 0 else ""


def names_base(tip, start=None):
    """The commit the names rule diffs TIP against. The cut: NAMES_SINCE when TIP descends from it, otherwise their
    merge base (a branch made from an older commit: only its own changes count). START's merge base with TIP when it
    is later than the cut. None when TIP shares no history with NAMES_SINCE (an orphan branch): nothing to check."""
    if not git_ok("cat-file", "-e", NAMES_SINCE + "^{commit}"):
        print(f"publish guard: {NAMES_SINCE[:9]} is not in this clone (shallow?): dropped names not checked", file=sys.stderr)
        return None
    cut = NAMES_SINCE if git_ok("merge-base", "--is-ancestor", NAMES_SINCE, tip) else git_out("merge-base", NAMES_SINCE, tip)
    if not cut:
        return None
    if start:
        base = git_out("merge-base", start, tip)
        if base and git_ok("merge-base", "--is-ancestor", cut, base):
            return base
    return cut


def check_names_since(tip, start, where, problems):
    """The names rule on the net change from names_base to TIP, and on the messages of the commits in between that
    were committed after NAMES_SINCE (a merged branch's older commits keep their messages)."""
    base = names_base(tip, start)
    if base is None:
        return
    check_names(git("diff", *DIFF_ISOLATION, *PATCH, "-M", "-U0", base, tip), where, problems,
                paths=git("diff", *DIFF_ISOLATION, "--name-only", "-z", "-M", "--diff-filter=ACR", base, tip))
    cut_time = int(git("show", "--no-show-signature", "-s", "--format=%ct", NAMES_SINCE).strip())
    # NUL between the fields and the commits: the one byte a message cannot hold.
    log = git("log", "--no-show-signature", "-z", "--format=%H%x00%ct%x00%B", f"{base}..{tip}", "--").split("\0")
    if len(log) % 3 != 1 or log[-1]:
        raise RuntimeError("unexpected output of git log: the commits and their messages are out of step")
    for c, when, body in zip(log[0::3], log[1::3], log[2::3]):
        if int(when) >= cut_time:
            check_message(universal(body), c[:9], problems)


def comment_chars():
    """The prefixes git's comment lines may start with, a tuple: core.commentChar or core.commentString (git 2.45 and
    later, any string), `#` by default. To git they are one setting: of the two, the one set last in configuration
    order is in effect. With `auto`, git picks one character of these, so any of them."""
    # -z: `key LF value NUL` for each setting, in the order git reads them.
    found = git_line("config", "-z", "--get-regexp", r"^core\.comment(char|string)$").split("\0")
    c = next((e.partition("\n")[2] for e in reversed(found) if e), "")
    return tuple("#;@!$%^&|:") if c == "auto" else (c or "#",)


def check_message(text, where, problems, comments=None):
    """A commit message. Stored (COMMENTS None): every line, as git keeps it. Being written (the commit-msg hook):
    git's comment lines (starting with one of COMMENTS) are skipped, and everything below a scissors line."""
    for n, line in enumerate(text.split("\n"), 1):
        if comments and line.startswith(comments):
            if ">8" in line and "-----" in line:
                break
            continue
        if text_has_name(line):
            problems.append(f"{where}: a dropped name in the commit message, line {n}")


def staged_is_gitlink(path):
    """Whether the staged PATH is a gitlink (mode 160000, a submodule)."""
    try:
        return git("ls-files", "--stage", "-z", "--", path).startswith("160000 ")
    except (UnicodeError, ValueError, OSError, subprocess.CalledProcessError):
        return False


def check_staged(problems):
    e = git("config", "user.email").strip()
    if not email_ok(e):
        problems.append("git config user.email is not an approved address for this repository")
    # `universal`: a path with a CR cannot be passed back to git everywhere, so it is reported as unreadable.
    for line in universal(git("diff", *DIFF_ISOLATION, "--cached", "--name-only", "--diff-filter=AMR", "-z")).split("\0"):
        if line and staged_is_gitlink(line):
            continue  # a submodule's commit id: there is no content in this repository to check
        if line:
            try:
                size = int(git("cat-file", "-s", f":{line}").strip())
            except (UnicodeError, ValueError, OSError, subprocess.CalledProcessError):
                # A path git printed that this platform cannot pass back (Windows: bytes that are not UTF-8, a CR):
                # it cannot be sized, so it cannot be checked, so the commit fails with this, not a traceback.
                problems.append(f"staged: the path {ascii(line)} cannot be read here (its name has a character this "
                                "system cannot pass on; rename the file)")
                continue
            check_path(line, size, "staged", problems)
    # -M whatever diff.renames says: a renamed file announces its new path, and its old lines are not added lines.
    diff = git("diff", *DIFF_ISOLATION, "--cached", *PATCH, "-M", "-U0")
    check_added_lines(diff, "staged", problems)
    check_names(diff, "staged", problems,
                paths=git("diff", *DIFF_ISOLATION, "--cached", "--name-only", "-z", "-M", "--diff-filter=ACR"))


# What `git log` is told, so that no user setting (log.showSignature, diff.relative, diff.ignoreSubmodules) changes
# what the guard reads: the streams below are framed by their own markers, and a signature check or a path cut to a
# subdirectory would shift them.
LOG_ISOLATION = ("--no-show-signature", "--no-relative", "--ignore-submodules=none")
COMMIT_HEADER = re.compile(r"\x01([0-9a-f]{40}|[0-9a-f]{64})")
GITLINK = "160000"


def toplevel():
    return git("rev-parse", "--show-toplevel").rstrip("\r\n")


def git_log(*rev_args_and_options):
    """The argument list of one `git log` run for the guard: from the top level of the work tree, isolated from the
    user's settings, ended with `--` (a revision is never taken for a path)."""
    return ["git", "-C", toplevel(), "-c", "core.quotePath=false", "log", *LOG_ISOLATION, *rev_args_and_options, "--"]


def run_log(cmd):
    r = subprocess.run(cmd, capture_output=True)
    if r.returncode:
        raise subprocess.CalledProcessError(r.returncode, cmd, r.stdout, r.stderr)
    return r.stdout.decode("utf-8", "surrogateescape")


def git_stream(cmd):
    """The output of CMD as lines, read as it is written (the history's patches are too big to hold at once), cut at
    LF only, bytes that are not UTF-8 kept as surrogates. Raises when git fails."""
    p = subprocess.Popen(cmd, stdout=subprocess.PIPE)
    out = io.TextIOWrapper(p.stdout, encoding="utf-8", errors="surrogateescape", newline="\n")
    for line in out:
        yield line[:-1] if line.endswith("\n") else line
    out.close()
    if p.wait():
        raise subprocess.CalledProcessError(p.returncode, cmd)


def blob_sizes(blobs):
    """{blob id: size in bytes} read with one `git cat-file --batch-check`. An id git does not have raises."""
    ids = sorted(set(blobs))
    if not ids:
        return {}
    r = subprocess.run(["git", "-C", toplevel(), "cat-file", "--batch-check"], input="".join(i + "\n" for i in ids),
                       check=True, capture_output=True, encoding="utf-8")
    sizes = {}
    for line in r.stdout.splitlines():
        parts = line.split(" ")
        if len(parts) != 3 or parts[1] == "missing" or not parts[2].isdigit():
            raise RuntimeError(f"git cat-file --batch-check could not size a blob: {line!r}")
        sizes[parts[0]] = int(parts[2])
    return sizes


def commit_changes(rev_args):
    """{commit: [(blob id or None, path)]} for the files each commit adds or changes (its type too), in one
    `git log --raw -z`. Every commit has an entry: no `--diff-filter`, which would leave out the header of a commit
    that only deletes. A merge lists the files it changes against all its parents (`--cc`: a file brought in by
    the merge itself). None for a gitlink (no content here to size) and for an all-zero id."""
    changes, cur = {}, None
    tokens = run_log(git_log(*rev_args, "--cc", "--raw", "-z", "--no-abbrev", "--no-renames", "--root",
                             "--format=%x01%H")).split("\0")
    i = 0
    while i < len(tokens):
        t = tokens[i].lstrip("\n")
        if t.startswith("\x01"):
            if not COMMIT_HEADER.fullmatch(t):
                raise RuntimeError(f"unexpected commit header in git log --raw: {t!r}")
            cur = changes.setdefault(t[1:], [])
            i += 1
        elif t.startswith(":") and cur is not None and i + 1 < len(tokens):
            fields = t.lstrip(":").split(" ")  # `:` (one parent) or `::` (a merge's `--cc`): modes, ids, status
            parents = (len(fields) - 3) // 2
            mode, blob = fields[parents], fields[-2]
            if set(fields[-1]) != {"D"}:  # a deleted file has nothing to check
                cur.append((None if mode == GITLINK or set(blob) == {"0"} else blob, tokens[i + 1]))
            i += 2
        elif t:
            raise RuntimeError(f"unexpected output of git log --raw: {t[:80]!r}")
        else:
            i += 1
    return changes


def check_commits(rev_args, problems):
    """Every commit of REV_ARGS: its author, committer and message, the paths and sizes of its files, and its added
    lines. Four git processes in all (messages, file lists, patches, sizes), not a few per commit.

    Every stream must name exactly the commits of the first one, or the run raises (a ref that moves during the run
    is enough to make them differ).

    It finds everything that reading each commit with `git show` and `git diff-tree` found on added lines, paths,
    sizes, messages and identities (that reading also reported some removed text: after a CR, `+`). It finds more: a
    path that starts with a colon, a gitlink's path, the files and objdump lines a merge itself brings in, a file
    whose type changed, and the pieces of an added line between bare CRs."""
    meta = run_log(git_log(*rev_args, "-z", "--format=%H%x00%ae%x00%ce%x00%B")).split("\0")
    commits = [(meta[i], meta[i + 1], meta[i + 2], meta[i + 3]) for i in range(0, len(meta) - 3, 4)]
    found = {c: [] for c, *_ in commits}
    if len(meta) % 4 != 1 or meta[-1] or not all(COMMIT_HEADER.fullmatch("\x01" + c) for c in found):
        raise RuntimeError("unexpected output of git log: the commits and their messages are out of step")
    changes = commit_changes(rev_args)
    if changes.keys() != found.keys():
        raise RuntimeError("git log --raw and git log did not list the same commits")
    sizes = blob_sizes(blob for files in changes.values() for blob, _ in files if blob)
    cur, lines, seen = None, [], set()
    for line in git_stream(git_log(*rev_args, "--cc", "-p", *PATCH, "-U0", "--root", "--format=%x01%H")):
        if COMMIT_HEADER.fullmatch(line):
            if cur is not None:
                check_added_lines("\n".join(lines), cur[:9], found[cur])
            cur, lines = line[1:], []
            seen.add(cur)
            if cur not in found:
                raise RuntimeError(f"git log -p named a commit that git log did not list: {cur}")
        elif cur is None:
            if line:
                raise RuntimeError(f"unexpected output of git log -p before a commit header: {line[:80]!r}")
        else:
            lines.append(line)
    if cur is not None:
        check_added_lines("\n".join(lines), cur[:9], found[cur])
    if seen != found.keys():
        raise RuntimeError("git log -p and git log did not list the same commits")
    for c, a, cm, body in commits:
        short, mine = c[:9], []
        for who, e in (("author", a), ("committer", cm)):
            if not email_ok(e):
                mine.append(f"{short}: {who} email is not approved")
        for m in EMAIL.finditer(body):
            if not email_ok(m.group(0)):
                mine.append(f"{short}: commit message contains a non-approved email")
        for blob, path in changes[c]:
            check_path(path, sizes[blob] if blob else None, short, mine)
        problems.extend(mine + found[c])


def main():
    args = sys.argv[1:]
    problems = []
    if args == ["--staged"]:
        check_staged(problems)
    elif len(args) == 2 and args[0] == "--range":
        check_commits([args[1]], problems)
        start, sep, tip = args[1].partition("..")
        if not sep:
            start, tip = None, args[1]
        check_names_since(tip, start, args[1], problems)
    elif args == ["--all"]:
        check_commits(["--all"], problems)
        check_names_since("HEAD", None, "HEAD", problems)
    elif len(args) == 2 and args[0] == "--message":
        with open(args[1], "rb") as f:
            check_message(f.read().decode("utf-8", "surrogateescape"), "commit message", problems, comment_chars())
    elif len(args) == 2 and args[0] == "--digest":
        print(digest(args[1]))
        return 0
    else:
        print(__doc__)
        return 2
    if problems:
        print("publish guard: refusing —", file=sys.stderr)
        for p in problems:
            print("  " + p, file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
