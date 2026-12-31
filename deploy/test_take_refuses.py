"""Tests for the refusing half of deploy/house_release.py take: what does not belong together."""

import hashlib
import http.server
import io
import os
import shutil
import sys
import tarfile
import tempfile
import threading
import unittest
from pathlib import Path

from security.run_program import run_program

MESSAGE = "the message of the commit that does not belong"
NEXT = "the message of the commit after it"
OTHER = "0" * 40


def object_bytes(kind, content):
    return kind.encode() + b" " + str(len(content)).encode() + b"\0" + content


def object_sha(kind, content):
    return hashlib.sha1(object_bytes(kind, content), usedforsecurity=False).hexdigest()


def make_commit(tree, parents, message):
    text = "tree " + tree + "\n" + "".join("parent " + p + "\n" for p in parents)
    return (text + "\n" + message + "\n").encode()


def make_tree(entries):
    return b"".join(m.encode() + b" " + n.encode() + b"\0" + bytes.fromhex(s) for m, n, s in entries)


def release_text(programs, panel):
    head = '{"programs": {"commit": "' + OTHER + '", "sha256": "'
    return (
        head
        + hashlib.sha256(programs).hexdigest()
        + '"}, "panel": {"commit": "'
        + OTHER
        + '", "sha256": "'
        + hashlib.sha256(panel).hexdigest()
        + '"}}'
    ).encode()


def chain(release, services_mode="40000", house=True, release_mode="100644"):
    tree3 = make_tree([(release_mode, "release.json", object_sha("blob", release))])
    entries = [("40000", "house", object_sha("tree", tree3))] if house else []
    tree2 = make_tree(entries)
    tree1 = make_tree([(services_mode, "services", object_sha("tree", tree2))])
    commits = object_bytes("commit", make_commit(object_sha("tree", tree1), [], MESSAGE))
    return tree1, tree2, tree3, commits


def make_archive(*names):
    buf = io.BytesIO()
    with tarfile.open(fileobj=buf, mode="w:gz") as archive:
        for name in names:
            info = tarfile.TarInfo(name)
            info.size = 6
            archive.addfile(info, io.BytesIO(b"hello\n"))
    return buf.getvalue()


def make_tar(files, link=None):
    buf = io.BytesIO()
    with tarfile.open(fileobj=buf, mode="w", format=tarfile.USTAR_FORMAT) as tar:
        for name, data in files:
            info = tarfile.TarInfo(name)
            if name == link:
                info.type = tarfile.SYMTYPE
                info.linkname = data.decode()
                tar.addfile(info)
            else:
                info.size = len(data)
                tar.addfile(info, io.BytesIO(data))
    return buf.getvalue()


class House(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        self.send_response(401)
        self.end_headers()

    def log_message(self, *args):
        pass


@unittest.skipUnless(os.geteuid() == 0, "the tests of take need root, run them with sudo")
class TakeRefuses(unittest.TestCase):
    def setUp(self):
        self.at = tempfile.mkdtemp(prefix="house-at-")
        self.last = tempfile.mkdtemp(prefix="house-last-")
        self.house = http.server.ThreadingHTTPServer(("127.0.0.1", 0), House)
        self.port = self.house.server_address[1]
        threading.Thread(target=self.house.serve_forever, daemon=True).start()

    def tearDown(self):
        self.house.shutdown()
        self.house.server_close()
        shutil.rmtree(self.at, ignore_errors=True)
        shutil.rmtree(self.last, ignore_errors=True)

    def command(self):
        return [
            sys.executable,
            "deploy/house_release.py",
            "--at",
            self.at,
            "--last",
            self.last,
            "--port",
            str(self.port),
            "--systemctl",
            "/usr/bin/true",
            "take",
        ]

    def build(self):
        programs, panel = make_archive("house", "hue-reader"), make_archive("index.html")
        release = release_text(programs, panel)
        tree1, tree2, tree3, commits = chain(release)
        names = ["commits", "tree-1", "tree-2", "tree-3", "release.json", "programs.tar.gz", "panel.tar.gz"]
        parts = [commits, tree1, tree2, tree3, release, programs, panel]
        files = [[name, data] for name, data in zip(names, parts, strict=True)]
        return files, [MESSAGE, release.decode()]

    def with_release(self, files, release):
        tree1, tree2, tree3, commits = chain(release)
        files[0][1], files[1][1], files[2][1], files[3][1], files[4][1] = commits, tree1, tree2, tree3, release
        return files

    def flip(self, files, index, pos):
        data = bytearray(files[index][1])
        data[pos] ^= 1
        files[index][1] = bytes(data)

    def state(self):
        """Every folder and every link below --at, and the list of the commits."""
        places = [Path(self.at, name) for name in sorted(os.listdir(self.at))]
        taken = Path(self.last, "taken")
        return (
            [
                (place.name, os.readlink(place) if place.is_symlink() else None)
                for place in places
                if place.is_dir() or place.is_symlink()
            ],
            taken.read_bytes() if taken.exists() else None,
        )

    def accept(self, files):
        """What nobody has changed is taken. So the change is the reason when something is refused."""
        result = run_program(self.command(), timeout=120, input=make_tar(files), capture_output=True)
        self.assertEqual(0, result.returncode, result)

    def refuse(self, what, secrets, link=None):
        payload = what if type(what) is bytes else make_tar(what, link)
        before = self.state()
        result = run_program(self.command(), timeout=120, input=payload, capture_output=True)
        self.assertEqual(1, result.returncode, result)
        lines = (result.stdout + result.stderr).decode("utf-8", "replace").strip().splitlines()
        self.assertEqual(1, len(lines), result)
        for secret in secrets:
            self.assertNotIn(secret, lines[0])
        self.assertEqual(before, self.state())

    def test_one_byte_changed_in_each_file(self):
        for index in range(7):
            with self.subTest(file=index):
                files, secrets = self.build()
                # in commits the flip lands on a digit of the tree number; in the message it would not matter
                pos = files[0][1].index(b"\0") + 6 if index == 0 else len(files[index][1]) // 2
                self.flip(files, index, pos)
                self.refuse(files, secrets)

    def test_one_byte_changed_in_the_second_commit(self):
        files, secrets = self.build()
        self.accept(files)
        first = files[0][1]
        parent = object_sha("commit", first.partition(b"\0")[2])
        right = object_bytes("commit", make_commit(object_sha("tree", files[1][1]), [parent], NEXT)) + first
        files[0][1] = right
        self.flip(files, 0, len(right) - 4)
        self.refuse(files, secrets + [NEXT])
        files[0][1] = right
        self.accept(files)

    def test_archives_with_changed_places(self):
        files, secrets = self.build()
        files[5][1], files[6][1] = files[6][1], files[5][1]
        self.refuse(files, secrets)

    def test_release_json_of_another_commit(self):
        files, secrets = self.build()
        other = release_text(b"other programs\n", b"other panel\n")
        files[4][1] = other
        self.refuse(files, secrets + [other.decode()])

    def test_tree_with_the_wrong_shape(self):
        cases = [
            ("services is a file", {"services_mode": "100644"}),
            ("house is not there", {"house": False}),
            ("release.json is a link", {"release_mode": "120000"}),
        ]
        for name, change in cases:
            with self.subTest(case=name):
                files, secrets = self.build()
                tree1, tree2, tree3, commits = chain(files[4][1], **change)
                files[0][1], files[1][1], files[2][1], files[3][1] = commits, tree1, tree2, tree3
                self.refuse(files, secrets)

    def test_release_json_with_the_wrong_fields(self):
        def big(release):
            sha = release.split(b'"sha256": "')[1][:64]
            return release.replace(sha, sha.upper())

        cases = [
            ("a field too much", lambda r: r[:-1] + b', "extra": 1}'),
            ("a field too few", lambda r: r.split(b', "panel"')[0] + b"}"),
            ("a field in the place of another", lambda r: r.replace(b'"panel"', b'"programs"')),
            ("a field twice", lambda r: r[:-1] + b", " + r[r.index(b'"panel"') :]),
            ("a checksum in big letters", big),
        ]
        for name, change in cases:
            with self.subTest(case=name):
                files, secrets = self.build()
                changed = change(files[4][1])
                self.refuse(self.with_release(files, changed), secrets + [changed.decode()])

    def test_tar_with_the_wrong_shape(self):
        files, secrets = self.build()
        twice = [list(e) for e in files]
        twice[5] = ["release.json", b"the name twice"]
        linked = [list(e) for e in files]
        linked[2] = ["tree-2", b"nowhere"]
        cases = [
            ("a file too much", files + [["extra", b"one file too much"]], None),
            ("a file too few", files[:6], None),
            ("another order", [files[1], files[0]] + files[2:], None),
            ("two names changed", [["tree-1", files[0][1]], ["commits", files[1][1]]] + files[2:], None),
            ("a name twice", twice, None),
            ("a link in place of a file", linked, "tree-2"),
        ]
        for name, entries, link in cases:
            with self.subTest(case=name):
                self.refuse(entries, secrets, link)

    def test_release_json_one_byte_too_large(self):
        files, secrets = self.build()
        release = files[4][1]
        self.refuse(self.with_release(files, release.ljust(4097)), secrets)
        self.accept(self.with_release(files, release.ljust(4096)))

    def test_tar_that_ends_in_the_middle(self):
        files, secrets = self.build()
        payload = make_tar(files)
        self.refuse(payload[: len(payload) // 2], secrets)

    def test_the_right_one_is_taken(self):
        self.accept(self.build()[0])

    def test_no_input_at_all(self):
        self.refuse(b"", [])

    def test_commit_length_wrong(self):
        for name, change in [("too large", 1), ("too small", -1), ("no number", None)]:
            with self.subTest(case=name):
                files, secrets = self.build()
                content = files[0][1].partition(b"\0")[2]
                head = b"commit \0" if change is None else b"commit " + str(len(content) + change).encode() + b"\0"
                files[0][1] = head + content
                self.refuse(files, secrets)
