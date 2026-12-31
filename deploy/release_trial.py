"""What the tests of deploy/house_release.py share: two folders of root, a played house, archives, and what a job sends.

There is no test in here. Each test gets new folders and a new house, and they go away at its end.
"""
import hashlib
import http.server
import io
import json
import os
import re
import sys
import tarfile
import tempfile
import threading
import types
import unittest
from pathlib import Path

from security.run_program import run_program

REPO = Path(__file__).resolve().parents[1]
ENDPOINT = "/api/home/v2/names"
WHO = "Test <test@example.com> 1700000000 +0000"


def archive(files):
    """A .tar.gz with these ordinary files, as bytes."""
    packed = io.BytesIO()
    with tarfile.open(fileobj=packed, mode="w:gz") as bundle:
        for name, data in files.items():
            info = tarfile.TarInfo(name)
            info.size, info.mode = len(data), 0o755
            bundle.addfile(info, io.BytesIO(data))
    return packed.getvalue()


def git_object(kind, content):
    return b"%s %d\0" % (kind.encode(), len(content)) + content


def number(kind, content):
    """The number that git gives to this object."""
    return hashlib.sha1(git_object(kind, content), usedforsecurity=False).hexdigest()


def tree(*entries):
    return b"".join(f"{mode} {name}\0".encode() + bytes.fromhex(found) for mode, name, found in entries)


def pack(parts, link=None):
    """The tar that `take` reads, out of pairs of a name and its bytes. The file named `link` becomes a link."""
    packed = io.BytesIO()
    with tarfile.open(fileobj=packed, mode="w") as bundle:
        for name, data in parts:
            info = tarfile.TarInfo(name)
            if name == link:
                info.type, info.linkname = tarfile.SYMTYPE, "nowhere"
            else:
                info.size = len(data)
            bundle.addfile(info, io.BytesIO(data))
    return packed.getvalue()


class Version:
    """Both archives of one version, and everything that a job sends together with them."""

    def __init__(self, seed="one"):
        self.programs = archive({name: f"{name} {seed}\n".encode() for name in ("house", "hue-reader")})
        self.panel = archive({"index.html": f"panel {seed}\n".encode()})
        sums = {"programs": self.programs, "panel": self.panel}
        self.set_release({part: {"commit": "0" * 40, "sha256": hashlib.sha256(data).hexdigest()}
                          for part, data in sums.items()})

    def set_release(self, release, services="40000", house=True, mode="100644"):
        """Another release.json (an object or bytes), or trees of another shape around it."""
        self.release = release if isinstance(release, bytes) else json.dumps(release).encode()
        lowest = tree((mode, "release.json", number("blob", self.release)))
        middle = tree(("40000", "house", number("tree", lowest))) if house else tree()
        self.trees = [tree((services, "services", number("tree", middle))), middle, lowest]

    def commit(self, parents=(), message="a commit"):
        """One commit of this version, and its number."""
        lines = [f"tree {number('tree', self.trees[0])}", *(f"parent {parent}" for parent in parents)]
        content = "\n".join([*lines, f"author {WHO}", f"committer {WHO}", "", message, ""]).encode()
        return content, number("commit", content)

    def parts(self, *commits):
        """The seven files in their order. The newest commit comes first, and after it the ones before it."""
        names = ["commits", "tree-1", "tree-2", "tree-3", "release.json", "programs.tar.gz", "panel.tar.gz"]
        chain = b"".join(git_object("commit", content) for content in commits)
        return dict(zip(names, [chain, *self.trees, self.release, self.programs, self.panel], strict=True))


class House(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        self.server.asked.append(self.path)
        self.send_response(self.server.trial.status() if self.path == ENDPOINT else 404)
        self.end_headers()

    def log_message(self, *args):
        pass


@unittest.skipUnless(os.geteuid() == 0, "the tests of the release program need root")
class Trial(unittest.TestCase):
    """`at` is the folder of the versions, `last` the one of the list, and `answer` what the played house says."""

    systemctl = "/usr/bin/true"

    def setUp(self):
        folder = tempfile.TemporaryDirectory(prefix="house-release-test-")
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)
        self.at, self.last = self.root / "at", self.root / "last"
        self.at.mkdir()
        self.last.mkdir()
        self.house = http.server.ThreadingHTTPServer(("127.0.0.1", 0), House)
        self.house.trial, self.house.asked = self, []
        self.answer = 401
        thread = threading.Thread(target=self.house.serve_forever, daemon=True)
        thread.start()
        self.addCleanup(thread.join, timeout=5)
        self.addCleanup(self.house.server_close)
        self.addCleanup(self.house.shutdown)

    def status(self):
        return self.answer

    def command(self, *words):
        options = ["--at", self.at, "--last", self.last]
        options += ["--port", self.house.server_port, "--systemctl", self.systemctl]
        return [sys.executable, "deploy/house_release.py", *map(str, options), *map(str, words)]

    def call(self, *words, given=b"", timeout=60):
        """One command with this input. `says` is everything that it has said."""
        done = run_program(self.command(*words), timeout=timeout, input=given, capture_output=True, cwd=REPO)
        return types.SimpleNamespace(code=done.returncode, says=(done.stdout + done.stderr).decode())

    def good(self, *words, given=b""):
        """A command that has to end with a 0. Gives back what it has said."""
        done = self.call(*words, given=given)
        self.assertEqual(done.code, 0, done.says)
        return done.says

    def put(self, name, version):
        """`put` for a version of its own: both archives go onto the disk first."""
        words = ["put", name]
        for part, data in (("programs", version.programs), ("panel", version.panel)):
            path = self.root / f"{part}.tar.gz"
            path.write_bytes(data)
            words += [path, hashlib.sha256(data).hexdigest()]
        return self.call(*words)

    def take(self, parts):
        """`take` with these parts: a dict of the seven files, or pairs of a name and its bytes."""
        return self.call("take", given=pack(parts.items() if isinstance(parts, dict) else parts))

    def taken(self):
        path = self.last / "taken"
        return path.read_text().splitlines() if path.is_file() else []

    def shown(self):
        """Every version that `shows` names."""
        return set(re.findall(r"[0-9a-f]{40}", self.good("shows")))

    def state(self):
        """What lies in both folders, byte for byte, but not the file for the lock."""
        found = {}
        for folder in (self.at, self.last):
            for path in sorted(folder.rglob("*")):
                if path.is_symlink():
                    found[str(path)] = os.readlink(path)
                elif path.name != ".release.lock":
                    found[str(path)] = path.read_bytes() if path.is_file() else None
        return found
