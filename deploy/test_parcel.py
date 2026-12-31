"""deploy/parcel.py: what is sent arrives, and nothing else does: no other file, no other size, and not for ever."""
import io
import json
import os
import signal
import tempfile
import threading
import unittest
from pathlib import Path
from unittest import mock

from deploy import parcel
from deploy import version

SMALL = 65536
SIGNATURES = 1048576
ARCHIVE = 209715200
KINDS = {
    "trust.json": {"trust.json": SMALL, "trust.json.sig": SMALL},
    "newest.json": {"newest.json": SMALL, "newest.jsonl": SIGNATURES},
    "version.json": {
        "version.json": SMALL, "version.jsonl": SIGNATURES, "programs.tar.gz": ARCHIVE, "panel.tar.gz": ARCHIVE,
        "panel.jsonl": SIGNATURES,
    },
}
LINE = b'{"trust.json": 3, "trust.json.sig": 10}\n'
FILES = b"{}\nsignature\n"
NO_PARCEL = "what arrives is no parcel"


def line(sizes):
    return json.dumps(sizes).encode() + b"\n"


class Written(Exception):
    """Somebody has written into a stream that takes nothing."""


class Trial(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory(prefix="parcel-test-")
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)
        self.addCleanup(os.umask, os.umask(0o022))

    def folder(self, **files):
        """A new folder with these files. A number is the size of a file without anything in it."""
        folder = Path(tempfile.mkdtemp(dir=self.root))
        for name, content in files.items():
            with (folder / name).open("wb") as output:
                output.truncate(content) if isinstance(content, int) else output.write(content)
        return folder

    def refused(self, sentence, does, *words):
        with self.assertRaises(version.Wrong) as caught:
            does(*words)
        self.assertEqual(str(caught.exception), sentence)

    def no_parcel(self, data):
        """What stands in the folder afterwards."""
        folder = self.folder()
        self.refused(NO_PARCEL, parcel.receive, io.BytesIO(data), folder)
        return [path.name for path in folder.iterdir()]


class Receive(Trial):
    def test_what_is_sent_arrives(self):
        archive = bytes(range(256)) * 7813
        for first, limits in KINDS.items():
            with self.subTest(first):
                files = {name: archive if limit == ARCHIVE else name.encode() for name, limit in limits.items()}
                stream = io.BytesIO()
                parcel.send(self.folder(**files), first, stream)
                stream.seek(0)
                folder = self.folder()
                self.assertEqual(parcel.receive(stream, folder), first)
                self.assertEqual({path.name: path.read_bytes() for path in folder.iterdir()}, files)
                self.assertEqual({path.stat().st_mode & 0o777 for path in folder.iterdir()}, {0o644})

    def test_each_file_is_on_the_disk(self):
        seen = []

        def fsync(number):
            seen.append((Path(os.readlink(f"/proc/self/fd/{number}")).name, os.fstat(number).st_size))

        sizes = {"version.json": 5, "version.jsonl": 6, "programs.tar.gz": 2000000, "panel.tar.gz": 7, "panel.jsonl": 8}
        with mock.patch.object(parcel.os, "fsync", fsync):
            parcel.receive(io.BytesIO(line(sizes) + b"x" * sum(sizes.values())), self.folder())
        self.assertEqual(seen, list(sizes.items()))

    def test_a_line_that_is_not_right(self):
        other_order = ("version.json", "version.jsonl", "panel.tar.gz", "programs.tar.gz", "panel.jsonl")
        cases = {
            "nothing at all": b"", "nothing in the line": b"\n", "null": b"null\n", "a number": b"3\n",
            "a list": b"[]\n", "a list of names": b'["trust.json", "trust.json.sig"]\n', "an empty object": b"{}\n",
            "no JSON": b"trust.json\n", "no text": LINE[:-1] + b"\xff\n" + FILES,
            "nobody knows it": LINE.replace(b"trust", b"other") + FILES,
            "a path": LINE.replace(b'"trust.json"', b'"../trust.json"') + FILES,
            "one is missing": b'{"trust.json": 3}\n{}\n',
            "one more": line({"trust.json": 3, "trust.json.sig": 10, "more": 1}) + FILES + b"x",
            "one stands there twice": LINE.replace(b"{", b'{"trust.json": 3, ') + FILES,
            "another order": line(dict.fromkeys(other_order, 1)) + b"abcde",
            "true": LINE.replace(b"3", b"true") + b"x" + b"signature\n",
            "a fraction": LINE.replace(b"3", b"3.0") + FILES, "a text": LINE.replace(b"3", b'"3"') + FILES,
            "0": LINE.replace(b"3", b"0") + b"signature\n", "less than 0": LINE.replace(b"3", b"-1") + b"signature\n",
            "no line break": LINE[:-1].ljust(4096) + FILES, "4097 signs": LINE[:-1].ljust(4096) + b"\n" + FILES,
        }
        for case, data in cases.items():
            with self.subTest(case):
                self.assertEqual(self.no_parcel(data), [])

    def test_a_line_of_4096_signs(self):
        self.assertEqual(parcel.receive(io.BytesIO(LINE[:-1].ljust(4095) + b"\n" + FILES), self.folder()), "trust.json")

    def test_too_little_and_too_much(self):
        whole = LINE + FILES
        for data, names in ((LINE, 1), (whole[:-1], 2), (LINE + b"{}\n", 2), (whole + b"x", 2)):
            with self.subTest(data=data):
                self.assertEqual(len(self.no_parcel(data)), names)

    def test_the_limits(self):
        for first, limits in KINDS.items():
            for name, limit in limits.items():
                with self.subTest(first, name=name):
                    sizes = {**dict.fromkeys(limits, 1), name: limit}
                    self.assertEqual(self.no_parcel(line(sizes)), [first])
                    self.assertEqual(self.no_parcel(line({**sizes, name: limit + 1})), [])
                    if limit < ARCHIVE:
                        data = line(sizes) + b"x" * sum(sizes.values())
                        self.assertEqual(parcel.receive(io.BytesIO(data), self.folder()), first)

    def test_it_does_not_wait_for_ever(self):
        def before(number, frame):
            self.fail("nobody has asked for this")

        self.addCleanup(signal.signal, signal.SIGALRM, signal.signal(signal.SIGALRM, before))
        end, other_end = os.pipe()
        with open(end, "rb") as stream, open(other_end, "wb", buffering=0) as other:
            other.write(LINE + b"{}")
            timer = threading.Timer(3, other.close)  # So that a mistake in the program does not hold the test up.
            timer.start()
            self.refused("what arrives has taken too long", parcel.receive, stream, self.folder(), 1)
            timer.cancel()
        self.assertIs(signal.getsignal(signal.SIGALRM), before)
        self.assertEqual(signal.alarm(0), 0)
        with mock.patch.object(parcel.signal, "alarm") as alarm:
            parcel.receive(io.BytesIO(LINE + FILES), self.folder())
        self.assertEqual(alarm.call_args_list, [mock.call(600), mock.call(0)])

    def test_a_file_that_is_there_already(self):
        folder = self.folder(**{"trust.json": b"old"})
        with self.assertRaises(FileExistsError):
            parcel.receive(io.BytesIO(LINE + FILES), folder)
        self.assertEqual((folder / "trust.json").read_bytes(), b"old")


class Send(Trial):
    def test_the_bytes_of_a_parcel(self):
        stream = mock.Mock(wraps=io.BytesIO())
        parcel.send(self.folder(**{"trust.json": b"{}\n", "trust.json.sig": b"signature\n"}), "trust.json", stream)
        self.assertEqual(stream.getvalue(), LINE + FILES)
        stream.flush.assert_called_once_with()

    def test_the_limits(self):
        stream = mock.Mock()
        stream.write.side_effect = Written
        for first, limits in KINDS.items():
            wrong = f"the files for a parcel with {first} are not here, or not of the right size"
            for name, limit in limits.items():
                with self.subTest(first, name=name):
                    sizes = {**dict.fromkeys(limits, 1), name: limit}
                    with self.assertRaises(Written):
                        parcel.send(self.folder(**sizes), first, stream)
                    for size in (0, limit + 1):
                        self.refused(wrong, parcel.send, self.folder(**{**sizes, name: size}), first, stream)
                    del sizes[name]
                    self.refused(wrong, parcel.send, self.folder(**sizes), first, stream)
        self.refused("the files for a parcel with other are not here, or not of the right size",
                     parcel.send, self.folder(other=1), "other", stream)

    def test_a_file_that_changes(self):
        folder = self.folder(**{"trust.json": 10, "trust.json.sig": 10})
        stream = mock.Mock()
        stream.write.side_effect = lambda data: (folder / "trust.json.sig").write_bytes(b"short")
        self.refused("a file has changed while the parcel with trust.json was sent",
                     parcel.send, folder, "trust.json", stream)
