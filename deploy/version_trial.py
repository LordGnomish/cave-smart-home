"""What the tests of deploy/make_version.py share: a GitHub that is played, with two repositories in which all is right.

There is no test in here. The program runs inside of the test, and gh, the clock and the environment are played.
"""
import contextlib
import datetime
import hashlib
import io
import json
import os
from pathlib import Path
import sys
import tempfile
from types import SimpleNamespace
import unittest
from unittest import mock
from urllib.parse import parse_qs
from urllib.parse import urlsplit

from deploy import make_version
from deploy import version
from security.run_program import ProgramError

OURS, PANEL = "owner/programs", "owner/panel"
RELEASE = ".github/workflows/release.yml"
COMMIT, NEWEST, BEFORE, FIRST = "a" * 40, "c" * 40, "b" * 40, "9" * 40
TREES = {COMMIT: "1" * 40, NEWEST: "3" * 40, BEFORE: "2" * 40, FIRST: "4" * 40}
RUN, HOUR = 53003353651, 60 * 60
PROGRAMS, FILE = b"the programs", b"the panel"


def sha256(data):
    return hashlib.sha256(data).hexdigest()


def a_commit(sha):
    return {"sha": sha, "commit": {"tree": {"sha": TREES[sha]}}}


def a_run(number, path, commit, **words):
    run = {"id": number, "path": f".github/workflows/{path}.yml", "event": "push", "head_branch": "main"}
    return run | {"head_sha": commit, "status": "completed"} | words


def a_job(number, name, end="success"):
    return {"id": number, "name": name, "status": "completed" if end else "in_progress", "conclusion": end}


def a_release(commit, data=FILE, number=700, **words):
    panel = {"id": number, "name": "panel.tar.gz", "size": len(data), "digest": f"sha256:{sha256(data)}"}
    assets = [{"id": number + 1, "name": "panel.cdx.json", "size": 2, "digest": "sha256:" + "0" * 64}, panel]
    return {"tag_name": f"build-{commit}", "draft": False, "assets": assets} | words


def rules(*names, app=15368):
    checks = [{"context": name, "integration_id": app} for name in names]
    return [{"type": "deletion"}, {"type": "required_status_checks", "parameters": {"required_status_checks": checks}}]


class Played(unittest.TestCase):
    """A GitHub that is played, with two repositories in which everything is right. A test changes it before it asks."""

    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.folder = Path(folder.name)
        (self.folder / "programs.tar.gz").write_bytes(PROGRAMS)
        self.parts = {"epoch": 2, "panel": {"repository": PANEL, "id": 1002}, "machine": {"from": 3, "to": 4}}
        self.env = {
            "GITHUB_REPOSITORY": OURS, "GITHUB_SHA": COMMIT, "GITHUB_REF": "refs/heads/main",
            "GITHUB_WORKFLOW_REF": f"{OURS}/{RELEASE}@refs/heads/main", "GITHUB_WORKFLOW_SHA": COMMIT,
            "GITHUB_RUN_ID": str(RUN), "GITHUB_RUN_NUMBER": "57", "GITHUB_EVENT_NAME": "push",
        }
        # What GitHub answers to each address, without the words behind the question mark. A list comes in pages.
        self.answers = {
            f"repos/{OURS}/releases": [], f"repos/{PANEL}": {"id": 1002},
            f"repos/{PANEL}/releases": [a_release(BEFORE), a_release(FIRST, b"the first panel", 800)],
            f"repos/{PANEL}/commits": [a_commit(NEWEST), a_commit(BEFORE), a_commit(FIRST)],
            f"repos/{OURS}/commits/{COMMIT}": a_commit(COMMIT), f"repos/{PANEL}/commits/{BEFORE}": a_commit(BEFORE),
            f"repos/{PANEL}/commits/{FIRST}": a_commit(FIRST),
            f"repos/{OURS}/rules/branches/main": rules("build", "gates"),
            f"repos/{PANEL}/rules/branches/main": rules("gates"),
            f"repos/{OURS}/actions/runs": [a_run(RUN, "release", COMMIT), a_run(11, "gates", COMMIT)],
            f"repos/{PANEL}/actions/runs": [a_run(21, "gates", BEFORE)],
            f"repos/{OURS}/actions/runs/{RUN}/jobs": [a_job(102, "version", None), a_job(101, "build")],
            f"repos/{OURS}/actions/runs/11/jobs": [a_job(111, "gates"), a_job(112, "size")],
            f"repos/{PANEL}/actions/runs/21/jobs": [a_job(211, "gates")],
        }
        self.files = {700: FILE, 800: b"the first panel"}
        self.signed = {(sha256(FILE), PANEL, BEFORE), (sha256(b"the first panel"), PANEL, FIRST)}
        self.fails = 0          # so many of the next questions are not answered; the last but one takes too long
        self.asked = []         # every question, as it came
        self.slept = 0          # the seconds that it has waited
        self.later = lambda: None  # is called after each time that it has waited

    def is_public(self, number, days=1, programs=COMMIT, panel=BEFORE, epoch=2, **words):
        """This version stands on the page of releases of our repository since so many days."""
        made = datetime.datetime.now(datetime.timezone.utc) - datetime.timedelta(days=days)
        data = json.dumps({
            "epoch": epoch, "number": number, "made": made.strftime("%Y-%m-%dT%H:%M:%SZ"),
            "parts": {"programs": {"commit": programs}, "panel": {"commit": panel}},
        }).encode()
        self.files[number] = data
        file = {"id": number, "name": "version.json", "size": len(data), "digest": f"sha256:{sha256(data)}"}
        release = {"tag_name": f"version-{number}", "draft": False, "assets": [file]} | words
        self.answers[f"repos/{OURS}/releases"].append(release)

    def gh(self, command, **options):
        """What gh does. Every address and every word that it does not know makes the test red."""
        self.assertEqual(command[0], "/opt/gh")
        self.assertTrue(options["capture_output"] and 0 < options["timeout"] <= 600)
        self.asked.append(command[1:])
        if self.fails:
            self.fails -= 1
            if self.fails == 1:
                raise ProgramError("it takes too long")
            return SimpleNamespace(returncode=1, stdout=b'{"message": "Not Found"}', stderr=b"gh: Not Found (HTTP 404)")
        good, data = self.verify(command[3:]) if command[1:3] == ["attestation", "verify"] else self.api(command[1:])
        return SimpleNamespace(returncode=0 if good else 1, stdout=data, stderr=b"")

    def verify(self, words):
        path, *words = words
        self.assertIn("--deny-self-hosted-runners", words)
        words.remove("--deny-self-hosted-runners")
        said = dict(zip(words[::2], words[1::2], strict=True))
        name = said["--repo"]
        self.assertEqual(said, {
            "--repo": name, "--cert-identity": f"https://github.com/{name}/{RELEASE}@refs/heads/main",
            "--source-ref": "refs/heads/main", "--source-digest": said["--source-digest"],
        })
        return (sha256(Path(path).read_bytes()), name, said["--source-digest"]) in self.signed, b"[]"

    def api(self, words):
        self.assertEqual(words[0], "api")
        address = urlsplit(words[-1])
        place, _, number = address.path.rpartition("/")
        if place.endswith("/releases/assets"):
            self.assertEqual(words[1:-1], ["-H", "Accept: application/octet-stream"])
            return True, self.files[int(number)]
        self.assertEqual(len(words), 2, words)
        answer, asks = self.answers[address.path], parse_qs(address.query)
        name = {"runs": "workflow_runs", "jobs": "jobs"}.get(address.path.rpartition("/")[2])
        if isinstance(answer, list):
            self.assertEqual(asks["per_page"], ["100"])
            page = int(asks.get("page", ["1"])[0])
            answer = answer[(page - 1) * 100:page * 100]
        return True, json.dumps({"total_count": 1, name: answer} if name else answer).encode()

    def wait(self, seconds):
        self.slept += seconds
        if seconds:
            self.later()

    def starts(self):
        """Runs the program in a folder with programs.tar.gz, and gives back how it ends and what it says."""
        for name in ("panel.tar.gz", "version.json"):
            (self.folder / name).unlink(missing_ok=True)
        parts = self.folder / "parts.json"
        parts.write_text(json.dumps(self.parts))
        said = io.StringIO()
        words = ["make_version.py", "--gh", "/opt/gh", "--parts", str(parts), str(self.folder)]
        with (mock.patch.object(make_version, "run_program", self.gh), mock.patch.dict(os.environ, self.env),
              mock.patch.object(make_version.time, "sleep", self.wait), mock.patch.object(sys, "argv", words),
              mock.patch.object(make_version.time, "monotonic", lambda: 1000 + self.slept),
              contextlib.redirect_stdout(said), contextlib.redirect_stderr(said)):
            return make_version.main(), said.getvalue()

    def good(self):
        """It makes a version, and the one who judges at home can read it."""
        code, said = self.starts()
        self.assertEqual(code, 0, said)
        return version.read_version((self.folder / "version.json").read_bytes()), said

    def refused(self, sentence):
        code, said = self.starts()
        self.assertEqual((code, said.splitlines()[-1]), (1, f"No version: {sentence}"))
        self.assertFalse((self.folder / "version.json").exists())
