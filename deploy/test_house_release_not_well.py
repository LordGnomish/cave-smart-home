import hashlib
import http.server
import io
import os
from pathlib import Path
import shutil
import sys
import tarfile
import tempfile
import threading
import time
import unittest
from security.run_program import run_program

ROOT = Path(__file__).resolve().parents[1]
ENDPOINT = "/api/home/v2/names"
UNITS = {"house", "hue-reader"}


class Answer(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        answer = self.server.answer.read_text().strip()
        if answer == "late":
            status = 401 if time.monotonic() - self.server.since >= 5 else 500
        else:
            status = int(answer)
        self.server.paths.append(self.path)
        self.send_response(status)
        self.send_header("Content-Length", "0")
        self.end_headers()

    def log_message(self, *args):
        pass


@unittest.skipUnless(os.geteuid() == 0, "these tests need root; run them with sudo")
class ReleaseTests(unittest.TestCase):
    def setUp(self):
        self.tmp = Path(tempfile.mkdtemp(prefix="house-release-"))
        os.chmod(self.tmp, 0o700)
        self.addCleanup(shutil.rmtree, self.tmp)
        self.at = self.tmp / "at"
        self.at.mkdir()
        for name, text in (("answer", "401"), ("plan", ""), ("calls", "")):
            (self.tmp / name).write_text(text)
        script = f"""#!{sys.executable}
import pathlib
import sys
root = pathlib.Path(__file__).parent
with (root / "calls").open("a") as log:
    log.write(" ".join(sys.argv[1:]) + "\\n")
if sys.argv[1:2] == ["restart"]:
    plan_file = root / "plan"
    plans = plan_file.read_text().splitlines()
    if plans:
        action = plans.pop(0)
        plan_file.write_text("\\n".join(plans))
        answer = "401" if action in ("old", "fail") else action
        (root / "answer").write_text(answer)
        if action == "fail":
            sys.exit(1)
"""
        self.systemctl = self.tmp / "systemctl"
        self.systemctl.write_text(script)
        self.systemctl.chmod(0o755)
        self.server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Answer)
        self.server.answer = self.tmp / "answer"
        self.server.paths = []
        self.server.since = time.monotonic()
        self.thread = threading.Thread(target=self.server.serve_forever, daemon=True)
        self.thread.start()
        self.addCleanup(self.thread.join, timeout=5)
        self.addCleanup(self.server.server_close)
        self.addCleanup(self.server.shutdown)

    def call(self, *args, timeout=45):
        command = [
            sys.executable,
            "deploy/house_release.py",
            "--at",
            str(self.at),
            "--port",
            str(self.server.server_port),
            "--systemctl",
            str(self.systemctl),
        ]
        result = run_program(command + list(args), timeout=timeout, text=True, capture_output=True, cwd=ROOT)
        self.check_calls()
        if self.server.paths:
            self.assertEqual(set(self.server.paths), {ENDPOINT})
        return result

    def check_calls(self):
        calls = [line.split() for line in (self.tmp / "calls").read_text().splitlines()]
        for index, call in enumerate(calls):
            self.assertIn(call[0], ("reset-failed", "restart"))
            self.assertEqual({unit.removesuffix(".service") for unit in call[1:]}, UNITS)
            if call[0] == "restart":
                self.assertGreater(index, 0)
                self.assertEqual(calls[index - 1][0], "reset-failed")

    def archive(self, name, programs):
        path = self.tmp / (name + ".tar.gz")
        files = {"house": b"house", "hue-reader": b"reader"} if programs else {"index.html": b"panel"}
        with tarfile.open(path, "w:gz") as tar:
            for filename, data in files.items():
                info = tarfile.TarInfo(filename)
                info.size, info.mode = len(data), 0o755
                tar.addfile(info, io.BytesIO(data))
        return path

    def put(self, name):
        programs = self.archive(name + "-programs", True)
        panel = self.archive(name + "-panel", False)
        before = (self.tmp / "calls").read_text()
        result = self.call(
            "put",
            name,
            str(programs),
            hashlib.sha256(programs.read_bytes()).hexdigest(),
            str(panel),
            hashlib.sha256(panel.read_bytes()).hexdigest(),
        )
        self.assertIn("restart ", (self.tmp / "calls").read_text()[len(before) :])
        return result

    def good(self, name):
        result = self.put(name)
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertEqual(Path(os.readlink(self.at / "now")).name, name)
        self.assertTrue(self.server.paths)

    def shows(self):
        result = self.call("shows", timeout=10)
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        return result.stdout

    def links(self):
        return tuple(
            os.readlink(self.at / name) if os.path.lexists(self.at / name) else None for name in ("now", "before")
        )

    def bad(self, name, plan):
        (self.tmp / "plan").write_text(plan)
        result = self.put(name)
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        self.assertFalse((self.at / name).exists())
        return result

    def old_sentence(self, result, name, healthy):
        says = f"{name} answers again" if healthy else f"{name} has no verified sign of life"
        self.assertIn(says, result.stderr)

    def test_failed_release_restores_links_shows_and_back(self):
        a, b, c = "0" * 40, "1" * 40, "2" * 40
        self.good(a)
        self.good(b)
        before = self.links(), self.shows()
        result = self.bad(c, "500\nold")
        self.assertEqual((self.links(), self.shows()), before)
        self.old_sentence(result, b, True)
        result = self.call("back")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        names = [Path(os.readlink(self.at / link)).name for link in ("now", "before")]
        self.assertEqual(names, [a, b])

    def test_old_silent_and_failed_restart(self):
        a, b, c = "0" * 40, "1" * 40, "2" * 40
        (self.tmp / "answer").write_text("503")
        self.good(a)
        before = self.links(), self.shows()
        result = self.bad(b, "200")
        self.assertEqual((self.links(), self.shows()), before)
        self.old_sentence(result, a, False)
        (self.tmp / "answer").write_text("401")
        result = self.bad(c, "fail\nold")
        self.assertEqual((self.links(), self.shows()), before)
        self.old_sentence(result, a, True)

    def test_delayed_401_is_a_sign_of_life(self):
        (self.tmp / "answer").write_text("late")
        self.server.since = started = time.monotonic()
        self.good("a" * 40)
        self.assertGreaterEqual(time.monotonic() - started, 4.5)
