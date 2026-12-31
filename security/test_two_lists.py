"""The two lists of the scanners. Examples for their rules are in semgrep.txt and semgrep-helpers.txt."""
import contextlib
import io
import json
import re
import shutil
import tempfile
import tokenize
import unittest
from pathlib import Path
from unittest import mock

import check_scan_paths as scan
from check_repository import GuardError, check_text, read_helpers, source_path
from run_program import run_program

ROOT = Path(__file__).resolve().parents[1]
SEMGREP = shutil.which("semgrep")
SHARED = "security/run_program.py"
KNOWN = [(SHARED, "B404"), (SHARED, "B603"), (SHARED, "B603")]


def read(name):
    return (ROOT / name).read_text(encoding="utf-8")


WORKFLOW = read(".github/workflows/security.yml")


def rules(name):
    """The rules of a Semgrep file: the id of each rule with its text."""
    return dict(re.findall(r"^  - id: (\S+)\n((?: {4}.*\n)+)", read(name), re.M))


class Lists(unittest.TestCase):
    def test_lists_name_only_files_that_are_here(self):
        self.assertEqual([name for name in scan.EXPECTED if not (ROOT / name).is_file()], [])
        self.assertEqual(len(scan.LISTS["references"]), 9)

    def test_the_list_of_the_tools_is_sorted_and_has_no_application_module(self):
        good = "# a word\nsecurity/a.py\ntests/b_2.py\n"
        self.assertEqual(read_helpers(good), {"security/a.py", "tests/b_2.py"})
        for text in ("tests/b.py\nsecurity/a.py\n", "tests/b.py\ntests/b.py\n", "reconcile.py\n", "new_reference.py\n",
                     "tests/../reconcile.py\n", "/tests/b.py\n", "tests/b\n", "tests/b.py \n", "\n"):
            with self.subTest(text=text), self.assertRaisesRegex(GuardError, "sorted, and each one once"):
                read_helpers(text)
        self.assertEqual(set(scan.LISTS["helpers"]) & set(scan.LISTS["references"]), set())

    def test_new_python_file_that_stands_in_no_list_is_red(self):
        for folder in ("", "tests/", "security/", "scripts/", "contracts/", "house/check/"):
            name = folder + "in_no_list.py"
            with self.subTest(name=name), self.assertRaisesRegex(GuardError, "explicit scanner scope"):
                source_path(name)
        with self.assertRaisesRegex(GuardError, "explicit scanner scope"):
            check_text("scripts/in_no_list", b"#!/usr/bin/env python3\n")
        self.assertEqual(check_text(SHARED, b"#!/usr/bin/env python3\n"), [])

    def test_workflow_scans_each_list_and_judges_the_reports(self):
        lines = [f"scan {name} {Path(config).name}" for name, config in scan.CONFIGS.items()]
        for line in (*lines, 'test "${#targets[@]}" -gt 0', "needs: [security-gates, python-scan-coverage]",
                     'python3 security/check_scan_paths.py verify "$scan_dir/inventory.json"'
                     ' "$sg" "$scan_dir/semgrep.json" "$bd" "$scan_dir/bandit.json" "$1"'):
            self.assertRegex(WORKFLOW, f"(?m)^ *{re.escape(line)}$")
        self.assertIn(" scan --test --strict --metrics=off --disable-version-check /src/security\n", WORKFLOW)

    def test_workflow_silences_nothing(self):
        semgrep, bandit = re.findall(" scan --config .*", WORKFLOW), re.findall(" -r .*", WORKFLOW)
        self.assertEqual((len(semgrep), len(bandit)), (2, 2))
        self.assertEqual(len(set(re.findall(r"semgrep/semgrep@\S+", WORKFLOW))), 1)
        for command in semgrep:
            self.assertIn(" --strict --error --metrics=off --disable-version-check --disable-nosem --no-git-ignore ", command)
        for command in bandit:
            self.assertIn(" --severity-level all --confidence-level all --ignore-nosec", command)
        self.assertNotRegex(WORKFLOW, r"--skip|--exclude-rule|--severity[ =]|continue-on-error")
        self.assertEqual(re.findall(" if: .*", WORKFLOW.split("  source-provenance:")[0]), [])

    def test_no_comment_silences_a_scanner(self):
        for name in scan.EXPECTED:
            with (ROOT / name).open("rb") as file:
                comments = [token.string for token in tokenize.tokenize(file.readline) if token.type == tokenize.COMMENT]
            self.assertNotRegex(" ".join(comments), "noqa|nosec|nosemgrep", name)


class Verdict(unittest.TestCase):
    def verify(self, name, bandit_findings, exits, semgrep_findings=()):
        """Judge made-up reports on one list. The exits are those of Semgrep and of Bandit."""
        metrics = {file: dict.fromkeys(scan.fields, 0) for file in scan.LISTS[name]}
        for file, _ in bandit_findings:
            metrics[file]["SEVERITY.LOW"] += 1
            metrics[file]["CONFIDENCE.HIGH"] += 1
        metrics["_totals"] = {field: sum(counts[field] for counts in metrics.values()) for field in scan.fields}
        inventory = {scan.CONFIGS[name]: {"sha256": "made up"}}
        reports = (inventory, {"errors": [], "results": semgrep_findings, "paths": {"scanned": scan.LISTS[name]}},
                   {"errors": [], "metrics": metrics,
                    "results": [{"filename": "/src/" + file, "test_id": rule} for file, rule in bandit_findings]})
        with tempfile.TemporaryDirectory() as folder, contextlib.redirect_stdout(io.StringIO()), \
                mock.patch.object(scan, "inventory", return_value=inventory):
            files = [Path(folder) / str(number) for number in range(3)]
            for file, report in zip(files, reports, strict=True):
                file.write_text(json.dumps(report))
            scan.main(["verify", str(files[0]), str(exits[0]), str(files[1]), str(exits[1]), str(files[2]), name])

    def assert_red(self, reason, *report):
        with self.subTest(report=report), self.assertRaisesRegex(scan.CoverageError, reason):
            self.verify(*report)

    def test_reference_with_a_finding_is_red(self):
        finding = [("reconcile.py", "B404")]
        self.verify("references", [], (0, 0))
        self.assert_red("SCANNER_EXIT", "references", finding, (0, 1))
        self.assert_red("SCANNER_EXIT", "references", [], (1, 0))
        self.assert_red("REPORT_FINDINGS_ERRORS", "references", finding, (0, 0))
        self.assert_red("REPORT_FINDINGS_ERRORS", "references", [], (0, 0), [{"check_id": "any"}])

    def test_helper_with_a_finding_is_red_except_for_the_three_of_the_shared_functions(self):
        other = "tests/test_reference.py"
        self.verify("helpers", KNOWN, (0, 1))
        for findings in ([], KNOWN[:1], KNOWN[:2], KNOWN[1:], [*KNOWN, KNOWN[0]], [*KNOWN, KNOWN[1]],
                         [*KNOWN, (other, "B603")], [*KNOWN, (SHARED, "B605")],
                         [*KNOWN[:2], (SHARED, "B602")], [*KNOWN[:2], (other, "B603")]):
            self.assert_red("HELPER_FINDINGS", "helpers", findings, (0, 1))
        self.assert_red("SCANNER_EXIT", "helpers", KNOWN, (0, 0))
        self.assert_red("SCANNER_EXIT", "helpers", KNOWN, (1, 1))
        self.assert_red("REPORT_FINDINGS_ERRORS", "helpers", KNOWN, (0, 1), [{"check_id": "any"}])


class Rules(unittest.TestCase):
    def test_each_rule_for_helpers_has_a_red_and_a_green_example(self):
        examples = read("security/semgrep-helpers.txt")
        for rule in rules(scan.HELPER_CONFIG):
            for mark in ("ruleid", "ok"):
                self.assertRegex(examples, f"(?m)^# {mark}: .*{rule}\\b")
        self.assertIn("# ruleid: cave-reference-no-process-execution\nimport subprocess\n", read("security/semgrep.txt"))
        self.assertEqual(set(scan.KNOWN_SEMGREP), {*rules(scan.CONFIG), *rules(scan.HELPER_CONFIG)})

    def test_dynamic_code_and_unsafe_data_are_red_in_both_lists(self):
        references, helpers = rules(scan.CONFIG), rules(scan.HELPER_CONFIG)
        both = references["cave-reference-no-dynamic-code"] + references["cave-reference-no-unsafe-deserialization"]
        self.assertEqual(re.findall("pattern: .*", helpers["cave-helper-no-dynamic-code"]), re.findall("pattern: .*", both))

    def test_only_the_shared_function_may_use_subprocess(self):
        self.assertEqual(re.findall("exclude: .*", read(scan.HELPER_CONFIG)), [f'exclude: ["**/{SHARED}"]'])
        self.assertIn("exclude: ", rules(scan.HELPER_CONFIG)["cave-helper-no-subprocess"])

    @unittest.skipUnless(SEMGREP, "Semgrep is not installed here. The job python-scan-coverage tries the examples.")
    def test_semgrep_agrees_with_the_examples(self):
        result = run_program([SEMGREP, "scan", "--test", "--strict", "--metrics=off", "--disable-version-check",
                              str(ROOT / "security")], timeout=300, capture_output=True, text=True)
        self.assertEqual(result.returncode, 0, result.stdout)
