"""The way forward of house_release.py take: which commits may come, in which order."""

import hashlib
import io
import json
import os
import shutil
import socket
import sys
import tarfile
import tempfile
import threading
import unittest
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

from security.run_program import run_program

SCRIPT = "deploy/house_release.py"
REPO = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
NOT_AFTER = "this commit does not come after the last one that was here"
AUTHOR = "author Test <test@invalid> 1700000000 +0000"
COMMITTER = "committer Test <test@invalid> 1700000000 +0000"


def object_id(kind, content):
    head = kind.encode() + b" " + str(len(content)).encode() + b"\0"
    return hashlib.sha1(head + content, usedforsecurity=False).hexdigest()


def make_commit(tree_id, parents, message):
    head = ["tree " + tree_id] + ["parent " + p for p in parents] + [AUTHOR, COMMITTER]
    return ("\n".join(head) + "\n\n" + message + "\n").encode()


def make_tree(entries):
    out = b""
    for mode, name, number in entries:
        out += mode.encode() + b" " + name.encode() + b"\0" + bytes.fromhex(number)
    return out


def make_archive(*names):
    buf = io.BytesIO()
    with tarfile.open(fileobj=buf, mode="w:gz") as archive:
        for name in names:
            info = tarfile.TarInfo(name)
            info.size = 6
            archive.addfile(info, io.BytesIO(b"hello\n"))
    return buf.getvalue()


def release_entry(tag, data):
    return {"commit": object_id("blob", tag), "sha256": hashlib.sha256(data).hexdigest()}


class Version:
    """The shared objects of one trial and the tar that take reads."""

    def __init__(self):
        self.programs = make_archive("house", "hue-reader")
        self.panel = make_archive("index.html")
        release = {"programs": release_entry(b"programs", self.programs), "panel": release_entry(b"panel", self.panel)}
        self.release = json.dumps(release).encode()
        self.t3 = make_tree([("100644", "release.json", object_id("blob", self.release))])
        self.t2 = make_tree([("40000", "house", object_id("tree", self.t3))])
        self.t1 = make_tree([("40000", "services", object_id("tree", self.t2))])
        self.tree_id = object_id("tree", self.t1)

    def commit(self, parents, message):
        content = make_commit(self.tree_id, parents, message)
        return content, object_id("commit", content)

    def take_tar(self, commits):
        blob = b"".join(b"commit %d\0" % len(content) + content for content in commits)
        members = [
            ("commits", blob),
            ("tree-1", self.t1),
            ("tree-2", self.t2),
            ("tree-3", self.t3),
            ("release.json", self.release),
            ("programs.tar.gz", self.programs),
            ("panel.tar.gz", self.panel),
        ]
        buf = io.BytesIO()
        with tarfile.open(fileobj=buf, mode="w") as tar:
            for name, data in members:
                info = tarfile.TarInfo(name)
                info.size = len(data)
                tar.addfile(info, io.BytesIO(data))
        return buf.getvalue()


class PlayedHouse(BaseHTTPRequestHandler):
    """A house at 127.0.0.1 that says 401: it is there and it answers."""

    def do_GET(self):
        self.send_response(401)
        self.send_header("Content-Length", "0")
        self.end_headers()

    def log_message(self, *args):
        pass


def start_house():
    server = ThreadingHTTPServer(("127.0.0.1", 0), PlayedHouse)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    return server


def dead_port():
    """A port where nobody answers."""
    sock = socket.socket()
    sock.bind(("127.0.0.1", 0))
    port = sock.getsockname()[1]
    sock.close()
    return port


class TakeForward(unittest.TestCase):
    def setUp(self):
        if os.geteuid() != 0:
            raise unittest.SkipTest("this test needs root")
        self.root = tempfile.mkdtemp(prefix="house-take-")
        self.at = os.path.join(self.root, "at")
        self.last = os.path.join(self.root, "last")
        os.mkdir(self.at)
        os.mkdir(self.last, 0o700)
        self.house = start_house()
        self.port = self.house.server_address[1]
        self.version = Version()

    def tearDown(self):
        self.house.shutdown()
        self.house.server_close()
        shutil.rmtree(self.root)

    def call(self, command, stdin=None, port=None):
        if port is None:
            port = self.port
        options = ["--at", self.at, "--last", self.last, "--port", str(port), "--systemctl", "/usr/bin/true"]
        return run_program(
            [sys.executable, SCRIPT, *options, command], timeout=90, input=stdin, capture_output=True, cwd=REPO
        )

    def take(self, commits, port=None):
        return self.call("take", stdin=self.version.take_tar(commits), port=port)

    def text(self, result):
        return (result.stdout + result.stderr).decode("utf-8", "replace")

    def shows(self):
        return self.text(self.call("shows"))

    def taken(self):
        path = os.path.join(self.last, "taken")
        if not os.path.isfile(path):
            return []
        with open(path) as handle:
            return handle.read().split()

    def state(self):
        said = self.shows()  # First, because each command leaves the file for its lock.
        return sorted(os.listdir(self.at)), self.taken(), said

    def test_comes_forward(self):
        first, h1 = self.version.commit([], "first")
        second, h2 = self.version.commit([h1], "second")
        fourth, h4 = self.version.commit([h2], "fourth that never came here")
        third, h3 = self.version.commit([h4], "third")
        self.assertEqual(self.take([first]).returncode, 0)
        self.assertEqual(self.take([second, first]).returncode, 0)
        self.assertEqual(self.take([third, fourth, second]).returncode, 0)
        self.assertIn(h3, self.shows())
        self.assertEqual(self.taken(), [h1, h2, h3])

    def test_refused(self):
        first, h1 = self.version.commit([], "first")
        second, h2 = self.version.commit([h1], "second")
        self.assertEqual(self.take([first]).returncode, 0)
        self.assertEqual(self.take([second, first]).returncode, 0)
        root, root_h = self.version.commit([], "root of another line")
        older, _ = self.version.commit([root_h], "older one that never came here")
        sibling, _ = self.version.commit([h1], "same parent as the one that runs")
        merge, _ = self.version.commit([h1, h2], "second parent is the last one here")
        message, _ = self.version.commit([], "no parent of its own\nparent " + h2)
        fourth, h4 = self.version.commit([h2], "fourth")
        gap, _ = self.version.commit([h4], "third whose parent is missing here")
        extra, _ = self.version.commit([h2], "one too much at the end")
        before = self.state()
        bad = [
            [second],
            [second, first],
            [older, root],
            [sibling, first],
            [merge, second],
            [message, second],
            [gap, second],
            [extra, second, first],
        ]
        for commits in bad:
            result = self.take(commits)
            self.assertEqual(result.returncode, 1, self.text(result))
            self.assertIn(NOT_AFTER, self.text(result))
            self.assertEqual(self.state(), before)

    def test_the_first_one_comes_alone(self):
        first, h1 = self.version.commit([], "first")
        second, _ = self.version.commit([h1], "second")
        before = self.state()
        result = self.take([second, first])
        self.assertEqual(result.returncode, 1, self.text(result))
        self.assertIn(NOT_AFTER, self.text(result))
        self.assertEqual(self.state(), before)

    def test_after_back(self):
        first, h1 = self.version.commit([], "first")
        second, h2 = self.version.commit([h1], "second")
        self.assertEqual(self.take([first]).returncode, 0)
        self.assertEqual(self.take([second, first]).returncode, 0)
        self.assertEqual(self.call("back").returncode, 0)
        self.assertIn(h1, self.shows())
        sibling, _ = self.version.commit([h1], "sibling")
        result = self.take([sibling, first])
        self.assertEqual(result.returncode, 1, self.text(result))
        self.assertIn(NOT_AFTER, self.text(result))
        third, h3 = self.version.commit([h2], "third")
        self.assertEqual(self.take([third, second]).returncode, 0)
        self.assertIn(h3, self.shows())
        self.assertEqual(self.taken(), [h1, h2, h3])

    def test_without_sign_of_life(self):
        first, h1 = self.version.commit([], "first")
        second, h2 = self.version.commit([h1], "second")
        self.assertEqual(self.take([first]).returncode, 0)
        before = self.state()
        result = self.take([second, first], port=dead_port())
        self.assertEqual(result.returncode, 1, self.text(result))
        self.assertEqual(self.state(), before)
        self.assertEqual(self.take([second, first]).returncode, 0)
        self.assertIn(h2, self.shows())
        self.assertEqual(self.taken(), [h1, h2])
