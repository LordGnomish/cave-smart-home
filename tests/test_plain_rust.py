"""Tests for scripts/plain_rust.py.

Every test makes a small repository in a temporary folder and starts the script as a
program with python3 -I and --root. The script itself is never imported.
"""
import os
import re
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from types import SimpleNamespace

REPO = Path(__file__).resolve().parents[1]
SCRIPT = REPO / "scripts" / "plain_rust.py"
PROOF_SIGNS = "≡≢→×λ∷¬⊥"


def header(frm):
    """The one line that every made file begins with."""
    return "// Made from " + frm + " by scripts/plain_rust.py. Change that file, not this one."


def list_toml(*entries):
    """The text of decisions/list.toml for (from, to) entries."""
    return "".join(f'[[file]]\nfrom = "{frm}"\nto = "{to}"\n\n' for frm, to in entries)


# What is taken away: the from file, its source, and what has to come after the first line.
REMOVALS = [
    (
        "src/a.rt",
        """\
#![targets("x86_64-linux")]
#[total]
fn f(x: bool) -> bool
    ensures always { x ≡ true → result ≡ true }
{
    return x;
}
""",
        """\
fn f(x: bool) -> bool
{
    return x;
}
""",
    ),
    (
        "src/a.rt",
        """\
#[total]
fn f(x: bool) -> bool
    ensures one {
        let s = "}{";
        x ≡ true
    }
    ensures two { result ≢ false }
{
    return x;
}
""",
        """\
fn f(x: bool) -> bool
{
    return x;
}
""",
    ),
    (
        "src/a.rt",
        """\
ghost { from Rattle.answer.types use Answer, Say };

#[total]
fn f() -> bool { true }
""",
        """\

fn f() -> bool { true }
""",
    ),
    (
        "src/a.rt",
        "#[test] #[total] fn f() { }\n",
        "#[test] fn f() { }\n",
    ),
    (
        "src/plain.rs",
        """\
macro_rules! m { () => { } }

fn helper() -> u8 { 1 }

#[test]
fn t() { assert!(helper() == 1); }
""",
        """\
macro_rules! m { () => { } }

fn helper() -> u8 { 1 }

#[test]
fn t() { assert!(helper() == 1); }
""",
    ),
    (
        "src/a.rt",
        """\
/// ensures and requires are only words in this comment.
#[total]
fn ensures_helper(requires_count: u8) -> u8
{
    // ensures { not a promise } and panics_only_if and total_if
    let s = "ensures NAME { ≡ } prove! ghost /*";
    return requires_count + 1;
}
""",
        """\
/// ensures and requires are only words in this comment.
fn ensures_helper(requires_count: u8) -> u8
{
    // ensures { not a promise } and panics_only_if and total_if
    let s = "ensures NAME { ≡ } prove! ghost /*";
    return requires_count + 1;
}
""",
    ),
    (
        "src/a.rt",
        """\
#[cfg(test)]
mod tests;

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct S { pub x: u8 }

#[derive(Debug, Hash, PartialOrd, Ord)]
pub struct T;

#[total]
#[must_use]
pub fn f(s: S) -> u8
    ensures one { result ≡ s.x }
{
    return s.x;
}
""",
        """\
#[cfg(test)]
mod tests;

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct S { pub x: u8 }

#[derive(Debug, Hash, PartialOrd, Ord)]
pub struct T;

#[must_use]
pub fn f(s: S) -> u8
{
    return s.x;
}
""",
    ),
]


def body_fault(fault, word):
    """A source whose only fault is fault on line 4, inside the body of the only function."""
    src = "#[total]\nfn f(x: u8) -> u8\n{\n    " + fault + "\n    return x;\n}\n"
    return src, 4, word


# What is refused: the source, the line, and the word that the refusal has to name.
REFUSALS = [
    body_fault("requires x < 10;", "requires"),
    body_fault("panics_only_if x > 5;", "panics_only_if"),
    body_fault("total_if x > 5;", "total_if"),
    body_fault("prove!(x < 10);", "prove"),
    body_fault("ghost { from a use B };", "ghost"),
    body_fault("let y = x ≡ 1;", "≡"),
    body_fault("let y = x ≢ 1;", "≢"),
    body_fault("let y = x → 1;", "→"),
    body_fault("let y = x × 1;", "×"),
    body_fault("let y = x λ 1;", "λ"),
    body_fault("let y = x ∷ 1;", "∷"),
    ("#[total]\nfn f() -> u8\n    ensures { 1 + 1 }\n{\n    return 1;\n}\n", 3, "ensures"),
    ("fn f() -> u8 { 1 }\n", 1, "total"),
    ("#[must_use]\nfn g() -> u8 { 2 }\n", 2, "total"),
    ("macro_rules! m { () => { } }\n", 1, "macro_rules"),
    ("#[inline]\n#[total]\nfn f() -> u8 { 1 }\n", 1, "inline"),
    ("#[total]\nfn f() -> u8\n{\n    #[allow(dead_code)]\n    let x = 1;\n    return x;\n}\n", 4, "allow"),
    ("#[derive(Serialize)]\nstruct S;\n", 1, "Serialize"),
    ("#[cfg(not(test))]\nmod other;\n", 1, "cfg"),
    ("#[derive(Clone, Default)]\nstruct S;\n", 1, "Default"),
    ("#[total]\nfn f() -> u8\n{\n    /* old */\n    return 1;\n}\n", 4, "/*"),
]


# A list that is not right.
BAD_LISTS = [
    list_toml(("src/a.rt", "decisions/src/a.rs"), ("src/b.rt", "decisions/src/a.rs")),
    '[[file]]\nfrom = "src/a.rt"\nto = "../out.rs"\n',
    '[[file]]\nfrom = "../secret.rt"\nto = "decisions/src/a.rs"\n',
    '[[file]]\nto = "decisions/src/a.rs"\n',
    '[[file]]\nfrom = "src/a.rt"\n',
    '[[file]]\nfrom = "src/a.rt"\nto = "decisions/src/a.rs"\nnote = "x"\n',
    'name = "house"\n' + list_toml(("src/a.rt", "decisions/src/a.rs")),
]


def plain_code(text):
    """The parts of the text that are neither in a comment nor in a "text"."""
    parts = []
    in_block = False
    in_string = False
    for line in text.split("\n"):
        i = 0
        while i < len(line):
            if in_block:
                end = line.find("*/", i)
                if end == -1:
                    i = len(line)
                else:
                    in_block = False
                    i = end + 2
            elif in_string:
                if line[i] == "\\":
                    i += 2
                else:
                    if line[i] == '"':
                        in_string = False
                    i += 1
            elif line.startswith("//", i):
                break
            elif line.startswith("/*", i):
                in_block = True
                i += 2
            elif line[i] == '"':
                in_string = True
                i += 1
            else:
                parts.append(line[i])
                i += 1
    return "".join(parts)


class PlainRust(unittest.TestCase):
    def setUp(self):
        self.repo = self.new_repo()

    def new_repo(self):
        place = tempfile.TemporaryDirectory()
        self.addCleanup(place.cleanup)
        repo = Path(place.name) / "repo"
        repo.mkdir()
        return repo

    def write(self, repo, rel, text):
        path = repo / rel
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")

    def build(self, repo, entries, files):
        self.write(repo, "decisions/list.toml", list_toml(*entries))
        for rel, text in files.items():
            self.write(repo, rel, text)

    def script(self, repo, *args):
        cmd = [sys.executable, "-I", str(SCRIPT), *args, "--root", str(repo)]
        proc = subprocess.run(cmd, cwd=repo, capture_output=True, timeout=60)
        self.assertEqual(proc.stderr.decode("utf-8"), "", "all output goes to stdout")
        return SimpleNamespace(returncode=proc.returncode, stdout=proc.stdout.decode("utf-8"))

    def made(self, repo, to):
        return (repo / to).read_text(encoding="utf-8")

    def files_under(self, repo, rel):
        base = repo / rel
        if not base.is_dir():
            return []
        return sorted(str(p.relative_to(repo)) for p in base.rglob("*") if p.is_file())

    def test_make_writes_each_file_of_the_list_and_its_folders(self):
        entries = [("src/a.rt", "decisions/src/a.rs"),
                   ("src/deep/b.rt", "decisions/src/deep/b.rs"),
                   ("src/plain.rs", "decisions/src/plain.rs")]
        files = {"src/a.rt": "#[total]\nfn f() -> bool\n{\n    true\n}\n",
                 "src/deep/b.rt": "#[total]\nfn g() -> u8\n{\n    1\n}\n",
                 "src/plain.rs": "fn helper() -> u8 { 1 }\n"}
        self.build(self.repo, entries, files)
        p = self.script(self.repo, "make")
        self.assertEqual(p.returncode, 0)
        self.assertEqual(p.stdout, "decisions/src/a.rs from src/a.rt\n"
                                   "decisions/src/deep/b.rs from src/deep/b.rt\n"
                                   "decisions/src/plain.rs from src/plain.rs\n")
        self.assertEqual(self.made(self.repo, "decisions/src/a.rs"),
                         header("src/a.rt") + "\nfn f() -> bool\n{\n    true\n}\n")
        self.assertEqual(self.made(self.repo, "decisions/src/deep/b.rs"),
                         header("src/deep/b.rt") + "\nfn g() -> u8\n{\n    1\n}\n")
        self.assertEqual(self.made(self.repo, "decisions/src/plain.rs"),
                         header("src/plain.rs") + "\nfn helper() -> u8 { 1 }\n")

    def test_what_is_taken_away(self):
        for frm, src, tail in REMOVALS:
            with self.subTest(first_line=src.splitlines()[0]):
                repo = self.new_repo()
                self.build(repo, [(frm, "decisions/src/out.rs")], {frm: src})
                p = self.script(repo, "make")
                self.assertEqual(p.returncode, 0, p.stdout)
                self.assertEqual(p.stdout, f"decisions/src/out.rs from {frm}\n")
                self.assertEqual(self.made(repo, "decisions/src/out.rs"), header(frm) + "\n" + tail)

    def test_what_is_refused(self):
        for src, line, word in REFUSALS:
            with self.subTest(first_line=src.splitlines()[0], word=word):
                repo = self.new_repo()
                self.build(repo, [("src/a.rt", "decisions/src/out.rs")], {"src/a.rt": src})
                p = self.script(repo, "make")
                self.assertEqual(p.returncode, 1)
                lines = p.stdout.splitlines()
                self.assertEqual(len(lines), 1, p.stdout)
                self.assertTrue(lines[0].startswith(f"src/a.rt:{line}:"), lines[0])
                self.assertIn(word, lines[0])
                self.assertEqual(self.files_under(repo, "decisions/src"), [])

    def test_a_refusal_in_the_second_file_of_the_list_writes_nothing_at_all(self):
        good = "#[total]\nfn f() -> bool\n{\n    true\n}\n"
        bad = "#[total]\nfn g(x: u8) -> u8\n{\n    requires x < 9;\n    return x;\n}\n"
        entries = [("src/good.rt", "decisions/src/good.rs"), ("src/bad.rt", "decisions/src/bad.rs")]
        self.build(self.repo, entries, {"src/good.rt": good, "src/bad.rt": bad})
        p = self.script(self.repo, "make")
        self.assertEqual(p.returncode, 1)
        lines = p.stdout.splitlines()
        self.assertEqual(len(lines), 1, p.stdout)
        self.assertTrue(lines[0].startswith("src/bad.rt:4:"), lines[0])
        self.assertIn("requires", lines[0])
        self.assertEqual(self.files_under(self.repo, "decisions/src"), [])

    def test_a_list_that_is_not_right(self):
        good = "#[total]\nfn f() -> bool\n{\n    true\n}\n"
        for text in BAD_LISTS:
            for args in (("make",), ("check",), ("names", "tests/cargo.list")):
                with self.subTest(first_line=text.splitlines()[0], command=args[0]):
                    repo = self.new_repo()
                    self.build(repo, [("src/a.rt", "decisions/src/a.rs")],
                               {"src/a.rt": good, "tests/cargo.list": "a::f: test\n"})
                    self.write(repo, "decisions/list.toml", text)
                    p = self.script(repo, *args)
                    self.assertEqual(p.returncode, 1)
                    lines = p.stdout.splitlines()
                    self.assertEqual(len(lines), 1, p.stdout)
                    self.assertNotEqual(lines[0].strip(), "")
                    self.assertEqual(self.files_under(repo, "decisions/src"), [])

    def test_check_writes_nothing_not_even_a_time_of_change(self):
        entries = [("src/a.rt", "decisions/src/a.rs"), ("src/plain.rs", "decisions/src/plain.rs")]
        self.build(self.repo, entries, {"src/a.rt": "#[total]\nfn f() -> bool\n{\n    true\n}\n",
                                         "src/plain.rs": "fn h() -> u8 { 1 }\n"})
        self.assertEqual(self.script(self.repo, "make").returncode, 0)
        before = {}
        for _, to in entries:
            path = self.repo / to
            before[to] = (path.read_text(encoding="utf-8"), os.stat(path).st_mtime_ns)
        p = self.script(self.repo, "check")
        self.assertEqual(p.returncode, 0)
        self.assertIn("2", p.stdout)
        for to, (text, mtime) in before.items():
            path = self.repo / to
            self.assertEqual(path.read_text(encoding="utf-8"), text)
            self.assertEqual(os.stat(path).st_mtime_ns, mtime)

    def test_check_notices_one_sign_changed_in_the_made_rs_file(self):
        self.one_sign_case("rs")

    def test_check_notices_one_sign_changed_in_the_rt_body_while_the_rs_stays(self):
        self.one_sign_case("rt")

    def one_sign_case(self, where):
        src = "#[total]\nfn f(x: u8) -> bool\n{\n    return x < 10;\n}\n"
        self.build(self.repo, [("src/a.rt", "decisions/src/a.rs")], {"src/a.rt": src})
        self.assertEqual(self.script(self.repo, "make").returncode, 0)
        rs = self.repo / "decisions/src/a.rs"
        rs_text = rs.read_text(encoding="utf-8")
        if where == "rs":
            rs.write_text(rs_text.replace("<", ">"), encoding="utf-8")
        else:
            (self.repo / "src/a.rt").write_text(src.replace("<", ">"), encoding="utf-8")
        p = self.script(self.repo, "check")
        self.assertEqual(p.returncode, 1)
        self.assertEqual(p.stdout.splitlines(), ["decisions/src/a.rs: is not what src/a.rt gives"])
        expected = rs_text if where == "rt" else rs_text.replace("<", ">")
        self.assertEqual(rs.read_text(encoding="utf-8"), expected)

    def test_check_says_one_line_for_each_file_that_is_not_right(self):
        entries = [("src/a.rt", "decisions/src/a.rs"), ("src/b.rt", "decisions/src/b.rs")]
        self.build(self.repo, entries, {"src/a.rt": "#[total]\nfn f() -> bool\n{\n    true\n}\n",
                                        "src/b.rt": "#[total]\nfn g() -> bool\n{\n    false\n}\n"})
        self.assertEqual(self.script(self.repo, "make").returncode, 0)
        (self.repo / "decisions/src/a.rs").write_text("changed\n", encoding="utf-8")
        (self.repo / "decisions/src/b.rs").unlink()
        self.write(self.repo, "decisions/src/stray.rs", "fn s() {}\n")
        self.write(self.repo, "decisions/src/answer/other.rs", "fn o() {}\n")
        self.write(self.repo, "decisions/src/lib.rs", "mod a;\n")
        p = self.script(self.repo, "check")
        self.assertEqual(p.returncode, 1)
        self.assertEqual(sorted(p.stdout.splitlines()), sorted([
            "decisions/src/a.rs: is not what src/a.rt gives",
            "decisions/src/b.rs: is missing",
            "decisions/src/stray.rs: nobody has named it",
            "decisions/src/answer/other.rs: nobody has named it",
        ]))
        self.assertEqual((self.repo / "decisions/src/a.rs").read_text(encoding="utf-8"), "changed\n")
        self.assertTrue((self.repo / "decisions/src/stray.rs").exists())
        self.assertFalse((self.repo / "decisions/src/b.rs").exists())

    def names_repo(self):
        entries = [("src/a.rt", "decisions/src/a.rs"),
                   ("answer/src/tests.rs", "decisions/src/answer/tests.rs")]
        files = {"src/a.rt": "#[total]\nfn f() -> bool\n{\n    true\n}\n\n#[test]\nfn one() { assert!(f()); }\n\n#[test]\nfn two() { assert!(f()); }\n",
                 "answer/src/tests.rs": "#[test]\nfn three() { }\n",
                 "tests/native.tests": "src/a.rt has 1 ensures, 0 requires, 1 #[total]\n"
                                       "src/a.rt tests one\n"
                                       "src/a.rt tests two\n"
                                       "answer/src/tests.rs tests three\n"
                                       "src/other.rt tests nine\n"
                                       "src/other.rt is not proved\n"}
        repo = self.new_repo()
        self.build(repo, entries, files)
        return repo

    def test_names_when_every_test_is_on_both_sides(self):
        repo = self.names_repo()
        self.write(repo, "tests/cargo.list", "a::one: test\na::two: test\nanswer::tests::three: test\n")
        p = self.script(repo, "names", "tests/cargo.list")
        self.assertEqual(p.returncode, 0)
        self.assertIn("3", p.stdout)

    def test_names_a_test_of_the_proof_that_stable_rust_does_not_run(self):
        repo = self.names_repo()
        self.write(repo, "tests/cargo.list", "a::one: test\nanswer::tests::three: test\n")
        p = self.script(repo, "names", "tests/cargo.list")
        self.assertEqual(p.returncode, 1)
        self.assertEqual(p.stdout.splitlines(), ["a::two: does not run with stable Rust"])

    def test_names_a_test_of_stable_rust_that_is_in_no_decision(self):
        repo = self.names_repo()
        self.write(repo, "tests/cargo.list",
                   "a::one: test\na::two: test\nanswer::tests::three: test\na::extra: test\n")
        p = self.script(repo, "names", "tests/cargo.list")
        self.assertEqual(p.returncode, 1)
        self.assertEqual(p.stdout.splitlines(), ["a::extra: is in no decision"])

    def test_without_root_the_folder_above_the_script_is_the_repository(self):
        repo = self.new_repo()
        self.build(repo, [("src/a.rt", "decisions/src/a.rs")],
                   {"src/a.rt": "#[total]\nfn f() -> bool\n{\n    true\n}\n"})
        script = repo / "scripts" / "plain_rust.py"
        script.parent.mkdir(parents=True)
        script.write_text(SCRIPT.read_text(encoding="utf-8"), encoding="utf-8")
        proc = subprocess.run([sys.executable, "-I", str(script), "make"],
                              cwd=repo, capture_output=True, timeout=60)
        self.assertEqual(proc.stderr.decode("utf-8"), "")
        self.assertEqual(proc.returncode, 0, proc.stdout.decode("utf-8"))
        self.assertEqual(proc.stdout.decode("utf-8"), "decisions/src/a.rs from src/a.rt\n")
        self.assertEqual((repo / "decisions/src/a.rs").read_text(encoding="utf-8"),
                         header("src/a.rt") + "\nfn f() -> bool\n{\n    true\n}\n")

    def test_the_two_real_decisions_of_the_repository(self):
        entries = [("src/hue_lamp.rt", "decisions/src/hue_lamp.rs"),
                   ("answer/src/lib.rt", "decisions/src/answer.rs")]
        files = {frm: (REPO / frm).read_text(encoding="utf-8") for frm, _ in entries}
        self.build(self.repo, entries, files)
        p = self.script(self.repo, "make")
        self.assertEqual(p.returncode, 0, p.stdout)
        self.assertEqual(p.stdout, "".join(f"{to} from {frm}\n" for frm, to in entries))
        for frm, to in entries:
            with self.subTest(file=frm):
                out = self.made(self.repo, to)
                src = files[frm]
                self.assertTrue(out.startswith(header(frm) + "\n"))
                rest = iter(src.split("\n"))
                for line in out.split("\n")[1:]:
                    self.assertTrue(any(line == s for s in rest), line)
                code = plain_code(out)
                for sign in PROOF_SIGNS:
                    self.assertNotIn(sign, code)
                self.assertNotRegex(code, r"\bensures\b")
                self.assertNotRegex(code, r"\bghost\b")
                self.assertNotIn("#[total]", out)
                for name in re.findall(r"\bfn (\w+)", src):
                    self.assertIn("fn " + name, out)


if __name__ == "__main__":
    unittest.main()
