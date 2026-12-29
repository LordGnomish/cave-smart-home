"""scripts/native_tests.py, tried without Rattle and Bazel, on the two files about the Hue lamp and their part of the list."""
import contextlib
import io
import json
from pathlib import Path
import re
import shutil
import tarfile
import tempfile
from types import SimpleNamespace
import unittest
from unittest import mock

from scripts import native_tests

ROOT = Path(__file__).resolve().parents[1]
LAMP, LIST = "src/hue_lamp.rt", "tests/native.tests"
SOURCE, WHOLE_LIST = ((ROOT / file).read_text(encoding="utf-8") for file in (LAMP, LIST))
TESTS, CONTRACTS = re.findall(r"#\[test\]\nfn (\w+)", SOURCE), re.findall(r"ensures (\w+) \{", SOURCE)
MISTAKES = re.findall(r'^(\S+) refuses "(.*)" for "(.+)" because of (\w+)$', WHOLE_LIST, re.M)


def crate(kind, file):
    return {"kind": kind, "root": file, "srcs": [file], "proved": True, "proves_on_build": True}


class NativeTests(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.repo, self.compiler, self.bazel = (Path(folder.name, name) for name in ("repo", "compiler", "bazel"))
        for name in ("src", "tests"):
            (self.repo / name).mkdir(parents=True)
        for file in ("MODULE.bazel", "MODULE.bazel.lock", LAMP, "src/hue_lamp_main.rt"):
            shutil.copy(ROOT / file, self.repo / file)
        (self.repo / "src/old.rt").write_text("#[total] fn old() -> bool ensures { result ≡ true } { true }", encoding="utf-8")
        lines = ["# src/old.rt refuses nothing", "", *re.findall("(?m)^src/hue_lamp.*", WHOLE_LIST), "src/old.rt is not proved"]
        (self.repo / LIST).write_text("\n".join(lines), encoding="utf-8")
        self.compiler.write_text("a made-up compiler")
        self.bazel.write_text("a made-up Bazel")
        self.commit, self.changes = "a1b2c3", ""
        self.rules = {
            "//:hue_lamp": crate("_library", "//:" + LAMP),
            "//:hue_lamp.dev": crate("_dev", "//:" + LAMP),
            "//:hue_lamp_files": {"kind": "filegroup", "srcs": ["//:BUILD.bazel", "//:src/old.rt"]},
            "//:hue_lamp_main": crate("_binary", "//:src/hue_lamp_main.rt"),
            "//:hue_lamp_test": {"kind": "_crate_test"},
            "//:hue_lamp_test_harness": crate("_binary", "@rattle//bazel/harness:plain.rt"),
        }
        self.ran, self.exit, self.refused_by = TESTS[:], 0, CONTRACTS
        self.asked, self.planted = [], []
        patch = mock.patch.multiple(
            native_tests, ROOT=self.repo, RATTLE=Path(folder.name), COMPILER=self.compiler, run_program=self.run_program,
            RIGHT={**native_tests.RIGHT, "Rattle": "a1b2c3", "compiler": native_tests.checksum(self.compiler),
                   "Bazel": native_tests.checksum(self.bazel)})
        patch.start()
        self.addCleanup(patch.stop)

    def run_program(self, command, cwd=None, **_):
        """Stands in for git, for Bazel, and for the program that has the prover look at one crate."""
        said, code = "", 0
        if command[1:] in (["rev-parse", "HEAD"], ["status", "--porcelain"]):
            said = self.commit + "\n" if "HEAD" in command else self.changes
        elif command[0] != str(self.bazel):
            self.planted.append((self.copy / LAMP).read_text(encoding="utf-8"))
            said = f"known: {CONTRACTS}\n" + "".join(f"goal returns-clause-{contract}, line 9\n" for contract in self.refused_by)
        else:
            self.assertEqual(command[1:4], ["--batch", "--ignore_all_rc_files", "--output_base=proved"])
            self.asked.append(command[4:])
            if command[4] == "query":
                kinds = {list: "stringListValue", bool: "booleanValue", str: "stringValue"}
                said = "\n".join(json.dumps({"rule": {"name": label, "ruleClass": rule["kind"], "attribute": [
                    {"name": fact, kinds[type(it)]: it} for fact, it in rule.items()]}}) for label, rule in self.rules.items())
            elif command[4] == "test":
                code = self.exit
                for label in (word for word in command if word.endswith("_test")):
                    log = self.repo / "bazel-testlogs" / label.strip("/:") / "test.log"
                    log.parent.mkdir(parents=True, exist_ok=True)
                    log.write_text("".join(f"ok      hue_lamp::{name}\n" for name in self.ran) + "ignored hue_lamp::more\n")
            else:
                self.copy = Path(cwd)
                self.assertEqual({file.name for file in self.copy.iterdir()}, {"MODULE.bazel", "MODULE.bazel.lock", "src", "tests"})
        return SimpleNamespace(returncode=code, stdout=said, stderr="")

    def prove(self):
        self.asked.clear()
        with contextlib.redirect_stdout(io.StringIO()) as said:
            native_tests.prove(self.bazel, Path("proved"))
        return said.getvalue()

    def assert_red(self, reason, asked=("query",)):
        with self.assertRaisesRegex(SystemExit, "(?s)^red: .*" + reason):
            self.prove()
        self.assertEqual([words[0] for words in self.asked], list(asked))

    def change(self, old, new, file=LAMP):
        text = (self.repo / file).read_text(encoding="utf-8")
        self.assertIn(old, text)
        (self.repo / file).write_text(text.replace(old, new, 1), encoding="utf-8")

    def test_everything_is_right(self):
        changes = [change for file, *change in MISTAKES if file == LAMP]
        self.assertEqual(self.prove(), f"green: all crates are proved, {len(TESTS)} tests ran, "
                                       f"and the prover refused {len(changes)} planted mistakes\n")
        query, test, run = self.asked
        self.assertEqual(query, ["query", "--lockfile_mode=error", "--output=streamed_jsonproto", "//..."])
        self.assertEqual(test[1:6], ["--lockfile_mode=error", "--jobs=1", "--keep_going", "--nocache_test_results",
                                     "--test_output=errors"])
        self.assertEqual(test[6:], [label for label in self.rules if label != "//:hue_lamp.dev"])
        self.assertEqual((run[1], run[3]), ("--lockfile_mode=error", "//:hue_lamp.dev"))
        self.assertEqual(self.planted, [SOURCE.replace(right, wrong) for wrong, right, _ in changes])
        self.assertEqual((self.repo / LAMP).read_text(encoding="utf-8"), SOURCE)

    def test_a_test_that_is_lost(self):
        self.change("#[test]\nfn hue_on_full", "fn hue_on_full")
        self.assert_red("only in tests/native.tests: src/hue_lamp.rt tests hue_on_full$")

    def test_a_test_with_another_name(self):
        self.change("fn hue_on_full", "fn hue_on_fill")
        self.assert_red("only in tests/native.tests: .* hue_on_full\n .*only in the sources: .* hue_on_fill$")

    def test_one_more_test_that_is_not_in_the_list(self):
        self.change("#[test]", "#[test]\n#[should_panic(expected = \"x\")]\nfn more() {}\n#[test]")
        self.assert_red("only in the sources: src/hue_lamp.rt tests more$")

    def test_a_file_that_no_crate_reads(self):
        (self.repo / "src/more.rt").write_text("#[test]\nfn more() {}\n")
        self.assert_red("only in the sources: src/more.rt is not proved\n    only in the sources: src/more.rt tests more$")

    def test_a_test_that_stands_in_the_sources_and_does_not_run(self):
        self.ran.remove("hue_on_full")
        self.assert_red("only in tests/native.tests: hue_on_full$", ["query", "test"])

    def test_a_test_target_that_no_step_runs(self):
        self.rules["//:more_test"] = {"kind": "_crate_test", "tags": ["manual"]}
        self.assert_red("only in the run: hue_on_full", ["query", "test"])
        self.assertIn("//:more_test", self.asked[1])
        del self.rules["//:more_test"], self.rules["//:hue_lamp_test"]
        self.assert_red("only in tests/native.tests: hue_on_full", ["query", "test"])

    def test_nothing_starts_with_another_tool_or_lock_file(self):
        for file in (self.compiler, self.bazel, self.repo / "MODULE.bazel", self.repo / "MODULE.bazel.lock"):
            with self.subTest(file=file.name):
                right = file.read_text(encoding="utf-8")
                file.write_text(right + "\n", encoding="utf-8")
                self.assert_red(f"(?i:another {file.name}): [0-9a-f]{{64}}$", [])
                file.write_text(right, encoding="utf-8")
        for self.commit, self.changes in (("a1b2c4", ""), ("a1b2c3", " M rattle/library/core/src/lib.rt\n")):
            with self.subTest(commit=self.commit):
                self.assert_red(f"another Rattle: {self.commit}", [])

    def test_a_proof_that_fails_although_all_tests_pass(self):
        self.exit = 1
        self.assert_red("a proof or a test failed", ["query", "test"])

    def test_a_crate_whose_proof_would_not_be_complete(self):
        for fact, it in {"proved": False, "proves_on_build": False, "unproved": ["a"], "axioms": ["a"], "shims": "//:a"}.items():
            with self.subTest(fact=fact), mock.patch.dict(self.rules["//:hue_lamp"], {fact: it}):
                self.assert_red("not be complete\n    //:hue_lamp$")

    def test_a_contract_that_is_taken_out(self):
        line = "    ensures never_another_number { result ≤ 2 }\n"
        for old, new, numbers in ((line, "", "17 ensures, 0 requires, 3"), (line, "//" + line, "17 ensures, 0 requires, 3"),
                                  (line, f"/*{line}*/", "17 ensures, 0 requires, 3"), ("#[total]\n", "", "18 ensures, 0 requires, 2"),
                                  (line, line + "    requires { ⊥ }\n", "18 ensures, 1 requires, 3")):
            with self.subTest(new=new, numbers=numbers):
                self.change(old, new)
                self.assert_red(f"only in the sources: src/hue_lamp.rt has {numbers} #")
                (self.repo / LAMP).write_text(SOURCE, encoding="utf-8")

    def test_a_planted_mistake_that_the_prover_accepts(self):
        self.refused_by = [contract for contract in CONTRACTS if contract != "never_another_number"]
        self.assert_red("not refuse this mistake .* because of never_another_number$", ["query", "test", "run"])

    def test_each_contract_has_a_planted_mistake_that_fits_the_source(self):
        self.assertEqual({contract for file, *_, contract in MISTAKES if file == LAMP}, set(CONTRACTS))
        for file, _, right, _ in MISTAKES:
            self.assertEqual((ROOT / file).read_text(encoding="utf-8").count(right), 1, right)

    def test_the_names_that_a_macro_makes(self):
        text = "#[test]\nfn one() {}\nmacro_rules! m { () => { $(#[test]\nfn $name() {})+ } }\nm! {\n    two:\n        a: 1;\n    three:\n}"
        self.assertEqual(native_tests.tests_in(text), ["one", "two", "three"])

    def test_the_compiler_comes_out_of_the_right_release_only(self):
        release, compiler = self.repo / "release", "rattle-0.2.0-linux-x86_64/rattle/build/rattle"
        with tarfile.open(release, "w:gz") as files:
            for file, name in ((self.repo / LAMP, "rattle"), (self.bazel, compiler), (self.repo / LAMP, compiler + "2")):
                files.add(file, name)
        with self.assertRaisesRegex(SystemExit, "red: this is another release"):
            native_tests.unpack(release)
        self.assertEqual(self.compiler.read_text(), "a made-up compiler")
        with mock.patch.object(native_tests, "RELEASE", native_tests.checksum(release)):
            native_tests.unpack(release)
        self.assertEqual(self.compiler.read_text(), "a made-up Bazel")


class Workflow(unittest.TestCase):
    def test_it_runs_always_and_may_only_read(self):
        text = (ROOT / ".github/workflows/native-proof.yml").read_text(encoding="utf-8")
        self.assertIn("\non:\n  pull_request:\n  push:\n    branches: [main]\npermissions:\n  contents: read\nconcurrency:\n", text)
        self.assertIn(f"          ref: {native_tests.RIGHT['Rattle']}\n", text)
        self.assertIn("    runs-on: ubuntu-26.04\n", text)
        self.assertNotRegex(text, r"\bif:|continue-on-error|\|\| (true|:)|set \+e|secrets|write")
