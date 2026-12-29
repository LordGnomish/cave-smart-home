"""scripts/native_tests.py, tried without Rattle and Bazel, on src/hue_lamp.rt and its lines in the list."""
import contextlib
import io
import json
from pathlib import Path
import re
import tarfile
import tempfile
from types import SimpleNamespace
import unittest
from unittest import mock

from scripts import native_tests
from scripts.native_tests import checksum, read

LAMP, DOOR, LIST, LOCK = "src/hue_lamp.rt", "door/src/main.rt", "tests/native.tests", "MODULE.bazel.lock"
SOURCE, WHOLE_LIST, COMMIT = read(LAMP), read(LIST), native_tests.RIGHT["Rattle"]
TESTS, CONTRACTS = re.findall(r"#\[test\]\nfn (\w+)", SOURCE), re.findall(r"ensures (\w+) \{", SOURCE)
MISTAKES = re.findall(r'^(\S+) refuses "(.*)" for "(.+)" because of (\w+) in (\w+)$', WHOLE_LIST, re.M)
GOALS = "".join(f"error: `{function}` has goals that its tactic doesn't prove\n  --> {LAMP}:9:1\n"
                f"    goal returns-then-on-clause-{contract}, line 9 : what was asked\n"
                for contract, function in dict.fromkeys(it[3:] for it in MISTAKES if it[0] == LAMP))
KINDS = {list: "stringListValue", bool: "booleanValue", str: "stringValue", type(None): "nodep"}


class NativeTests(unittest.TestCase):
    def setUp(self):
        place = tempfile.TemporaryDirectory()
        self.addCleanup(place.cleanup)
        self.repo = Path(place.name, "repo")
        lines = ["# src/old.rt refuses nothing", "", *re.findall(f"(?m)^{LAMP} .*", WHOLE_LIST),
                 f"{DOOR} has 0 ensures, 0 requires, 0 #[total]", "src/old.rt is not proved", ""]
        for file, text in {LAMP: SOURCE, LIST: "\n".join(lines), DOOR: "fn main() {}\n", "src/old.rt": "#[total] fn old() {}\n",
                           LOCK: read(LOCK), "MODULE.bazel": read("MODULE.bazel"), "../compiler": "one", "../bazel": "two"}.items():
            self.write(file, text)
        crates = {"//:hue_lamp": ("_library", "//:" + LAMP), "//:hue_lamp.dev": ("_dev", "//:" + LAMP),
                  "//door:door": ("_binary", "//door:src/main.rt"), "//:harness": ("_binary", "@rattle//bazel:plain.rt")}
        self.rules = {label: {"kind": kind, "root": file, "srcs": [file], **native_tests.COMPLETE}
                      for label, (kind, file) in crates.items()}
        self.rules["//:hue_lamp_files"] = {"kind": "filegroup", "srcs": ["//:src/old.rt"]}
        self.rules["//:hue_lamp_test"] = {"kind": "_crate_test"}
        self.commit, self.changes, self.ran, self.exit = "a1b2c3", "", TESTS[:], 0
        # What the prover says of the file as it is, and of a file with a mistake.
        self.looks = {SOURCE: ("", 0), "changed": (GOALS, 1)}
        self.asked, self.planted = [], []
        patch = mock.patch.multiple(
            native_tests, ROOT=self.repo, RATTLE=Path(place.name), COMPILER=self.repo / "../compiler", run_program=self.run_program,
            RIGHT={**native_tests.RIGHT, "Rattle": self.commit, "compiler": checksum(self.repo / "../compiler"),
                   "Bazel": checksum(self.repo / "../bazel")})
        patch.start()
        self.addCleanup(patch.stop)

    def write(self, file, text):
        (self.repo / file).parent.mkdir(parents=True, exist_ok=True)
        (self.repo / file).write_text(text, encoding="utf-8")

    def run_program(self, command, cwd=None, **_):
        """Stands in for git, for Bazel, and for the program that has the prover look at a crate."""
        said, code = {"HEAD": self.commit, "--porcelain": self.changes}.get(command[-1], ""), 0
        if len(command) == 1:
            self.planted.append((self.copy / LAMP).read_text(encoding="utf-8"))
            said, code = self.looks.get(self.planted[-1], self.looks["changed"])
        elif command[0].endswith("/bazel"):
            self.assertEqual(command[1:4] + command[5:6],
                             ["--batch", "--ignore_all_rc_files", "--output_base=proved", "--lockfile_mode=error"])
            self.asked.append(command[4:5] + command[6:])
            if command[4] == "query":
                said = "\n".join(json.dumps({"rule": {"name": label, "ruleClass": rule["kind"], "attribute": [
                    {"name": fact, KINDS[type(it)]: it} for fact, it in rule.items()]}}) for label, rule in self.rules.items())
            elif command[4] == "test":
                code = self.exit
                for label in (word for word in command if word.endswith("_test")):
                    log = "".join(f"ok      hue_lamp::{name}\n" for name in self.ran) + "ignored hue_lamp::more\n"
                    self.write(f"bazel-testlogs/{label.strip('/:')}/test.log", log)
            else:
                self.copy = Path(cwd)
                self.assertFalse((self.copy / "bazel-testlogs").exists())
        return SimpleNamespace(returncode=code, stdout=said, stderr=said)

    def prove(self):
        self.asked.clear()
        with contextlib.redirect_stdout(io.StringIO()) as said:
            native_tests.prove(self.repo / "../bazel", Path("proved"))
        return said.getvalue()

    def assert_red(self, reason, *asked):
        """It ends for this reason, and before that Bazel was only asked for this."""
        with self.assertRaisesRegex(SystemExit, "(?s)^red: .*" + reason):
            self.prove()
        self.assertEqual([words[0] for words in self.asked], list(asked))

    def test_everything_is_right(self):
        changes = [change for file, *change in MISTAKES if file == LAMP]
        *mistakes, end = self.prove().splitlines()
        self.assertEqual(end, f"green: all crates are proved, {len(TESTS)} tests ran, "
                              f"and the prover refused {len(changes)} planted mistakes")
        self.assertEqual([line.partition(". Also open: ")[0] for line in mistakes], re.findall(f"(?m)^{LAMP} refuses .*", WHOLE_LIST))
        query, test, run = self.asked
        self.assertEqual(query, ["query", "--output=streamed_jsonproto", "//..."])
        self.assertEqual(test, ["test", "--jobs=1", "--keep_going", "--nocache_test_results", "--test_output=errors",
                                *(label for label in self.rules if label != "//:hue_lamp.dev")])
        self.assertEqual(run[2:], ["//:hue_lamp.dev"])
        self.assertEqual(self.planted, [SOURCE, *(SOURCE.replace(right, wrong) for wrong, right, *_ in changes)])

    def test_a_test_that_is_lost(self):
        self.write(LAMP, SOURCE.replace("#[test]\nfn hue_on_full", "fn hue_on_full"))
        self.assert_red("only in tests/native.tests: src/hue_lamp.rt tests hue_on_full$", "query")

    def test_a_test_with_another_name(self):
        self.write(LAMP, SOURCE.replace("fn hue_on_full", "fn hue_on_fill"))
        self.assert_red("only in tests/native.tests: .* hue_on_full\n .*only in the sources: .* hue_on_fill$", "query")

    def test_one_more_test_that_is_not_in_the_list(self):
        self.write(LAMP, SOURCE + "#[test]\n#[should_panic(expected = \"x\")]\nfn more() {}\n")
        self.assert_red("only in the sources: src/hue_lamp.rt tests more$", "query")

    def test_a_file_that_no_crate_reads(self):
        self.write("src/more.rt", "#[test]\nfn more() {}\n")
        self.assert_red("in the sources: src/more.rt is not proved\n .* in the sources: src/more.rt tests more$", "query")

    def test_the_same_name_of_a_test_in_two_crates(self):
        self.write(DOOR, "#[test]\nfn hue_on_full() {}\n")
        self.write(LIST, read(LIST) + f"{DOOR} tests hue_on_full")
        self.assert_red("the name of a test stands only once in the whole repository\n    hue_on_full\n    hue_on_full$", "query")

    def test_a_test_that_stands_in_the_sources_and_does_not_run(self):
        self.ran.remove("hue_on_full")
        self.assert_red("only in tests/native.tests: hue_on_full$", "query", "test")

    def test_a_test_target_that_no_step_runs(self):
        self.rules["//:more_test"] = {"kind": "_crate_test", "tags": ["manual"]}
        self.assert_red("only in the run: hue_on_full", "query", "test")
        self.assertIn("//:more_test", self.asked[1])
        del self.rules["//:more_test"], self.rules["//:hue_lamp_test"]
        self.assert_red("only in tests/native.tests: hue_on_full", "query", "test")

    def test_nothing_starts_with_another_tool_or_lock_file(self):
        for file, name in (("../compiler", "compiler"), ("../bazel", "Bazel"), ("MODULE.bazel", "MODULE.bazel"), (LOCK, LOCK)):
            with self.subTest(name=name):
                right = read(file)
                self.write(file, right + "\n")
                self.assert_red(f"nothing starts\n    another {name}: [0-9a-f]{{64}}$")
                self.write(file, right)
        for self.commit, self.changes in (("a1b2c4", ""), ("a1b2c3", "\n M rattle/library/core/src/lib.rt")):
            with self.subTest(commit=self.commit):
                self.assert_red(f"nothing starts\n    another Rattle: {self.commit}{self.changes}$")

    def test_a_proof_that_fails_although_all_tests_pass(self):
        self.exit = 1
        self.assert_red("bazel test failed", "query", "test")

    def test_a_crate_whose_proof_would_not_be_complete(self):
        wrong = {"proved": False, "proves_on_build": False, "unproved": ["a"], "axioms": ["a"], "shims": "//:a"}
        for fact, it in wrong.items():
            with self.subTest(fact=fact), mock.patch.dict(self.rules["//:hue_lamp"], {fact: it}):
                self.assert_red("not be complete\n    //:hue_lamp$", "query")

    def test_a_crate_that_does_not_say_whether_its_proof_is_complete(self):
        for fact in native_tests.COMPLETE:
            with self.subTest(fact=fact), mock.patch.dict(self.rules["//:hue_lamp"]):
                del self.rules["//:hue_lamp"][fact]
                self.assert_red("not be complete\n    //:hue_lamp$", "query")

    def test_a_contract_that_is_taken_out(self):
        line = "    ensures never_another_number { result ≤ 2 }\n"
        for old, new, numbers in ((line, "", "17 ensures, 0 requires, 3"), (line, "//" + line, "17 ensures, 0 requires, 3"),
                                  (line, f"/*{line}*/", "17 ensures, 0 requires, 3"), ("#[total]\n", "", "18 ensures, 0 requires, 2"),
                                  (line, line + "    requires { ⊥ }\n", "18 ensures, 1 requires, 3")):
            with self.subTest(new=new, numbers=numbers):
                self.write(LAMP, SOURCE.replace(old, new, 1))
                self.assert_red(f"only in the sources: src/hue_lamp.rt has {numbers} #", "query")

    def test_a_planted_mistake_that_is_not_refused_because_of_its_contract(self):
        for looks in ((GOALS, 0), (GOALS.replace(", line", "_2, line"), 1), (GOALS.replace("clause-", "clause-not_"), 1),
                      (GOALS.replace("    goal ", "    known "), 1), (GOALS.replace("returns-then-on", "other-requires"), 1),
                      (GOALS.replace("` has", "_2` has"), 1), (GOALS.replace(LAMP, DOOR), 1), ("", 1)):
            with self.subTest(looks=looks):
                self.looks["changed"] = looks
                self.assert_red('not refuse this mistake because of this contract\n    src/hue_lamp.rt refuses "', "query", "test", "run")

    def test_a_planted_mistake_that_does_not_even_compile(self):
        broken = f"error[E0308]: mismatched types\n  --> {LAMP}:9:1\n"
        for looks in (broken + GOALS, GOALS + broken, "error: this file cannot be read\n" + GOALS):
            self.looks["changed"] = looks, 1
            self.assert_red(r'not even compile, so it says nothing about the contract\n    src/hue_lamp.rt refuses "', "query", "test", "run")

    def test_a_goal_belongs_to_the_error_right_above_it(self):
        self.looks["changed"] = GOALS.replace("    goal ", f"warning: something else\n  --> {LAMP}:9:1\n    goal "), 1
        self.assert_red('not refuse this mistake because of this contract\n    src/hue_lamp.rt refuses "', "query", "test", "run")

    def test_what_else_stays_open_is_shown_and_not_red(self):
        first, *others = [" in ".join(it) for it in dict.fromkeys(it[3:] for it in MISTAKES if it[0] == LAMP)]
        self.assertIn(f"because of {first}. Also open: {', '.join(sorted(others))}\n", self.prove())
        self.looks["changed"] = GOALS + "    goal overflow_add-result, line 9 : a sum\n", 1
        self.assertIn(f", overflow_add-result in {others[-1].split()[-1]}\n", self.prove())

    def test_a_contract_without_a_planted_mistake(self):
        for word, number in (("because of never_another_number ", 1), (" refuses ", len(CONTRACTS))):
            with self.subTest(word=word):
                self.write(LIST, "".join(line for line in read(LIST).splitlines(True) if word not in line or line[0] == "#"))
                needed = r"\n    only in the sources: src/hue_lamp.rt needs a mistake because of never_\w+ in \w+"
                self.assert_red(f"same({needed}){{{number}}}$", "query")

    def test_a_contract_that_nobody_can_name(self):
        for new in ("ensures {", "ensures{", "ensures\n    {"):
            self.write(LAMP, SOURCE.replace("ensures never_another_number {", new))
            self.assert_red("in the sources: src/hue_lamp.rt needs a mistake because of a contract without a name in hue_power_class$", "query")
        self.write(LAMP, SOURCE + "impl Door { fn hue_power_class() ensures never_another_number { ⊤ } {} }\n")
        self.write(LIST, read(LIST).replace("has 18 ensures", "has 19 ensures"))
        self.assert_red("only in the sources: src/hue_lamp.rt needs a mistake because of never_another_number in hue_power_class$", "query")

    def test_a_text_that_does_not_stand_exactly_once_in_its_file(self):
        self.write(LAMP, SOURCE.replace("return 2;", "return 1 + 1;") + "// if on {\n")
        self.assert_red("stands exactly once in its file(\n    src/hue_lamp.rt refuses .* for \"(return 2;|if on {)\" .*){3}$", "query")

    def test_a_crate_that_is_refused_before_a_mistake_is_planted(self):
        for self.looks[SOURCE] in ((GOALS, 1), (GOALS, 0), ("", 1)):
            self.assert_red("the prover refuses src/hue_lamp.rt before a mistake is planted$", "query", "test", "run")

    def test_the_names_that_a_macro_makes(self):
        text = "#[test]\nfn one() {}\nmacro_rules! m { () => { $(#[test]\nfn $name() {})+ } }\nm! {\n    two:\n        a: 1;\n    three:\n}"
        self.assertEqual(native_tests.tests_in(text), ["one", "two", "three"])

    def test_the_compiler_comes_out_of_the_right_release_only(self):
        release, compiler, place = self.repo / "release", "rattle-0.2.0-linux-x86_64/rattle/build/rattle", self.repo / "build/rattle"
        with tarfile.open(release, "w:gz") as files:
            for file, name in ((LAMP, "rattle"), ("../bazel", compiler), (LAMP, compiler + "2")):
                files.add(self.repo / file, name)
        with mock.patch.object(native_tests, "COMPILER", place):
            with self.assertRaisesRegex(SystemExit, "red: this is another release"):
                native_tests.unpack(release)
            self.assertFalse(place.exists())
            with mock.patch.object(native_tests, "RELEASE", checksum(release)):
                native_tests.unpack(release)
        self.assertEqual((place.read_text(), place.stat().st_mode & 0o777), ("two", 0o700))


class Files(unittest.TestCase):
    def test_each_contract_has_a_planted_mistake_that_fits_the_source(self):
        self.assertEqual({contract for file, *_, contract, _ in MISTAKES if file == LAMP}, set(CONTRACTS))
        self.assertEqual([right for file, _, right, *_ in MISTAKES if read(file).count(right) != 1], [])

    def test_the_workflow_always_runs_the_script_and_may_only_read(self):
        text = read(".github/workflows/native-proof.yml")
        for part in ("on:\n  pull_request:\n  push:\n    branches: [main]\npermissions:\n  contents: read\nconcurrency:\n",
                     "    runs-on: ubuntu-26.04\n    timeout-minutes: 60\n", f"          ref: {COMMIT}\n",
                     "        run: python3 cave-smart-home/scripts/native_tests.py prove bazel proved\n"):
            self.assertIn("\n" + part, text)
        for part in ("uses: ", "uses: actions/checkout@[0-9a-f]{40} # v", "persist-credentials: false\n"):
            self.assertEqual(len(re.findall(part, text)), 2, part)
        self.assertNotRegex(text, r"\bif:|continue-on-error|\|\| (true|:)|set \+e|shell:|secrets|write")
