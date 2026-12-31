import hashlib
import http.server
import io
import os
import re
import sys
import tarfile
import tempfile
import threading
import unittest
from pathlib import Path
from security.run_program import run_program

REPO = Path(__file__).resolve().parents[1]
ENDPOINT = "/api/home/v2/names"


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


class House(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        status = self.server.answer if self.path == ENDPOINT else 404
        self.send_response(status)
        self.end_headers()

    def log_message(self, *args):
        pass


@unittest.skipUnless(os.geteuid() == 0, "house release tests need root")
class HouseReleaseTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory(prefix="house-release-test-")
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.root.chmod(0o700)
        self.at = self.root / "house"
        self.tags = {}
        self.server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), House)
        self.server.answer = 401
        self.thread = threading.Thread(target=self.server.serve_forever, daemon=True)
        self.thread.start()
        self.addCleanup(self.stop_house)

    def stop_house(self):
        self.server.shutdown()
        self.server.server_close()
        self.thread.join(timeout=5)

    def call(self, *args):
        command = [
            sys.executable,
            "deploy/house_release.py",
            "--at",
            str(self.at),
            "--port",
            str(self.server.server_port),
            "--systemctl",
            "/usr/bin/true",
            *args,
        ]
        return run_program(command, timeout=40, text=True, capture_output=True, cwd=REPO)

    def ok(self, *args):
        result = self.call(*args)
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        return result.stdout

    def archive(self, label, files):
        path = self.root / f"{label}.tar.gz"
        with tarfile.open(path, "w:gz") as bundle:
            for name, data in files.items():
                info = tarfile.TarInfo(name)
                info.size = len(data)
                info.mode = 0o755
                bundle.addfile(info, io.BytesIO(data))
        return path

    def release(self, tag):
        programs = self.archive(
            f"{tag}-programs",
            {
                "house": f"house {tag}\n".encode(),
                "hue-reader": f"hue {tag}\n".encode(),
            },
        )
        panel = self.archive(f"{tag}-panel", {"index.html": f"panel {tag}\n".encode()})
        return programs, panel

    def put(self, name, archives):
        programs, panel = archives
        return self.call("put", name, str(programs), digest(programs), str(panel), digest(panel))

    def install(self, name, tag):
        archives = self.release(tag)
        result = self.put(name, archives)
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.tags[name] = tag
        return archives

    def check(self, now, before, others=()):
        expected = {now, before, *others} - {None}
        for link, target in (("now", now), ("before", before)):
            path = self.at / link
            if target is None:
                self.assertFalse(path.exists() or path.is_symlink())
            else:
                self.assertTrue(path.is_symlink())
                self.assertEqual(path.resolve(), (self.at / target).resolve())
        actual = {p.name for p in self.at.iterdir() if p.is_dir() and not p.is_symlink()}
        self.assertEqual(actual, expected)
        for name in expected:
            base = self.at / name
            tag = self.tags[name]
            self.assertEqual((base / "house").read_text(), f"house {tag}\n")
            self.assertEqual((base / "hue-reader").read_text(), f"hue {tag}\n")
            self.assertEqual((base / "panel/index.html").read_text(), f"panel {tag}\n")
        output = self.ok("shows")
        shown = set(re.findall(r"[0-9a-f]{40}", output))
        self.assertEqual(shown, expected)

    def snapshot(self):
        return [
            (str(p), os.readlink(p) if p.is_symlink() else p.read_bytes() if p.is_file() else None)
            for p in sorted(self.at.rglob("*"))
        ]

    def test_put_back_and_name_reuse(self):
        one, two = f"{1:040x}", f"{2:040x}"
        self.install(one, "one")
        self.check(one, None)
        second = self.install(two, "two")
        self.check(two, one)
        self.ok("back")
        self.check(one, two)
        self.ok("back")
        self.check(two, one)
        result = self.put(two, second)
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        unchanged = self.snapshot()
        result = self.put(two, self.release("other"))
        self.assertNotEqual(result.returncode, 0)
        self.assertEqual(self.snapshot(), unchanged)

    def test_pruning_and_back(self):
        names = [f"{n:040x}" for n in range(7)]
        for n, name in enumerate(names[:5]):
            self.install(name, f"v{n}")
        self.check(names[4], names[3], [names[2]])
        self.ok("back")
        self.check(names[3], names[4], [names[2]])
        self.install(names[5], "v5")
        self.ok("back")
        self.install(names[6], "v6")
        self.check(names[6], names[3], [names[5], names[4]])

    def test_back_without_before_and_503(self):
        self.server.answer = 503
        name = f"{9:040x}"
        self.install(name, "503")
        self.check(name, None)
        unchanged = self.snapshot()
        result = self.call("back")
        self.assertNotEqual(result.returncode, 0)
        self.assertEqual(self.snapshot(), unchanged)
