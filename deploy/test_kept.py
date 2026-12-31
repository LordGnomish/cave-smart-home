"""deploy/kept.py: what the machine remembers between two commands, also when it stops while it writes that down."""
import os
import shutil
import signal
import tempfile
import time
import unittest
from pathlib import Path
from unittest import mock

from deploy import kept
from deploy import version

OLD = {"form": 1, "generation": 2, "epoch": 1, "number": 56, "trust": 4}
OLD |= {"went_back": [54], "newest": "2027-01-04T02:00:00Z"}
NEW = OLD | {"number": 57, "went_back": [54, 57], "newest": "2027-01-05T02:00:00Z"}
NOWHERE = "the counter cannot be read in any of its two places"
NOON = 1799150400.0  # 2027-01-05T12:00:00Z
# What can be wrong with a file. Each one gets its path and what stands in it.
DAMAGES = {
    "gone": lambda path, data: path.unlink(),
    "a link": lambda path, data: (path.rename(path.with_name("other")), path.symlink_to("other")),
    "a folder": lambda path, data: (path.unlink(), path.mkdir()),
    "a pipe": lambda path, data: (path.unlink(), os.mkfifo(path)),
    "a second name": lambda path, data: os.link(path, path.with_name("other")),
    "of another user": lambda path, data: os.chown(path, 490, 0),
    "for the group": lambda path, data: path.chmod(0o664),
    "for everybody": lambda path, data: path.chmod(0o646),
    "empty": lambda path, data: path.write_bytes(b""),
    "cut off": lambda path, data: path.write_bytes(data[:-10]),
    "too large": lambda path, data: path.write_bytes(data + b" " * 65536),
}


class Stop(BaseException):
    """The power goes off."""


@unittest.skipUnless(os.geteuid() == 0, "these tests need root")
class Trial(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory(prefix="kept-test-")
        self.addCleanup(folder.cleanup)
        self.last, self.base, self.run_folder = (Path(folder.name, name) for name in ("last", "base", "run"))
        for path in (self.last, self.base, self.run_folder):
            path.mkdir()
            path.chmod(0o755)
        self.kept = kept.Kept(self.last, self.base, self.run_folder)
        signal.alarm(60)  # A pipe may not hold anything up.
        self.addCleanup(signal.alarm, 0)

    def put(self, folder, counter):
        path = folder / "counter.json"
        path.write_bytes(version.write_counter(counter))
        path.chmod(0o644)
        return path

    def refused(self, sentence, does, *words):
        with self.assertRaises(version.Wrong) as caught:
            does(*words)
        self.assertEqual(str(caught.exception), sentence)


class Steps(Trial):
    """`steps` has every fsync and every replace, each with its path. `ends` is None, or the number of a step, `before`
    or `after`, and what is raised there."""

    def setUp(self):
        super().setUp()
        self.steps, self.ends = [], None
        for name in ("fsync", "replace"):
            patch = mock.patch.object(kept.os, name, self.counted(name, getattr(os, name)))
            patch.start()
            self.addCleanup(patch.stop)

    def counted(self, name, does):
        def step(first, *more):
            path = first if name == "replace" else os.readlink(f"/proc/self/fd/{first}")
            self.steps.append((name, str(path), *map(str, more)))
            here = self.ends and self.ends[0] == len(self.steps)
            if here and self.ends[1] == "before":
                raise self.ends[2]
            does(first, *more)
            if here:
                raise self.ends[2]
        return step

    def test_six_steps(self):
        self.kept.save_counter(NEW)
        expected = []
        for folder in (self.last, self.base):
            new, final = str(folder / ".counter.json.new"), str(folder / "counter.json")
            expected += [("fsync", new), ("replace", new, final), ("fsync", str(folder))]
        self.assertEqual(self.steps, expected)

    def test_a_stop_at_each_step(self):
        for number in range(1, 7):
            for when in ("before", "after"):
                for what in (Stop(), OSError(5, "the disk has a fault")):
                    with self.subTest(number=number, when=when, what=what):
                        self.put(self.last, OLD)
                        self.put(self.base, OLD)
                        self.steps.clear()
                        self.ends = (number, when, what)
                        with self.assertRaises(type(what)):
                            self.kept.save_counter(NEW)
                        first_is_there = number > 2 or (number == 2 and when == "after")
                        self.assertEqual(self.kept.counter(), NEW if first_is_there else OLD)
        self.ends = None
        self.kept.save_counter(NEW)
        for folder in (self.last, self.base):
            self.assertEqual([path.name for path in folder.iterdir()], ["counter.json"])


class Counter(Trial):
    def fresh(self):
        for path in self.last.parent.iterdir():
            if path.is_symlink() or path.is_file():
                path.unlink()
            else:
                shutil.rmtree(path)
        for path in (self.last, self.base):
            path.mkdir(mode=0o755)

    def files(self):
        return {path: path.read_bytes() for path in self.last.parent.rglob("*") if path.is_file()}

    def damage(self, folder, how):
        """NEW stands in this place, and something is wrong with the file. So it may not count."""
        path = self.put(folder, NEW)
        DAMAGES[how](path, path.read_bytes())

    def test_one_file(self):
        path = self.base / "example"
        self.assertIsNone(kept.read_file(path))
        (self.base / ".example.new").write_bytes(b"what a stopped command has left, and it is longer")
        kept.write_file(path, b"0123456789")
        self.assertEqual(kept.read_file(path, most=10), b"0123456789")
        self.refused(f"{path} cannot be believed", kept.read_file, path, 9)
        kept.write_file(path, b"x" * 65536)
        self.assertEqual(kept.read_file(path), b"x" * 65536)
        kept.write_file(path, b"x" * 65537)
        self.refused(f"{path} cannot be believed", kept.read_file, path)

    def test_what_is_saved_is_read(self):
        self.assertIsNone(self.kept.counter())
        self.addCleanup(os.umask, os.umask(0o077))
        self.kept.save_counter(NEW)
        self.assertEqual(kept.Kept(self.last, self.base, self.run_folder).counter(), NEW)
        for folder in (self.last, self.base):
            path = folder / "counter.json"
            self.assertEqual(path.read_bytes(), version.write_counter(NEW))
            self.assertEqual(path.stat().st_mode & 0o777, 0o644)

    def test_one_place_is_not_right(self):
        for bad, good in ((self.last, self.base), (self.base, self.last)):
            for how in DAMAGES:
                with self.subTest(folder=bad.name, how=how):
                    self.fresh()
                    self.damage(bad, how)
                    self.put(good, OLD)
                    self.assertEqual(self.kept.counter(), OLD)
                    if how not in ("gone", "empty", "cut off"):
                        self.refused(f"{bad / 'counter.json'} cannot be believed", self.kept.place, bad)

    def test_no_place_is_right(self):
        for first, second in (("cut off", "gone"), ("gone", "cut off"), ("empty", "a link")):
            with self.subTest(first=first, second=second):
                self.fresh()
                self.damage(self.last, first)
                self.damage(self.base, second)
                self.refused(NOWHERE, self.kept.counter)

    def test_the_greater_one_counts(self):
        older = OLD | {"generation": 3, "trust": 6}
        for one, other in ((older, NEW), (NEW, older)):
            self.put(self.last, one)
            self.put(self.base, other)
            self.assertEqual(self.kept.counter(), NEW | {"generation": 3, "trust": 6})

    def test_a_folder_that_is_not_the_one_of_root(self):
        changes = {
            "for the group": lambda folder: folder.chmod(0o775),
            "of another user": lambda folder: os.chown(folder, 490, 0),
            "a link": lambda folder: (folder.rename(folder.with_name("moved")), folder.symlink_to("moved")),
            "a file": lambda folder: (folder.rename(folder.with_name("moved")), folder.write_bytes(b"")),
        }
        for bad, good in ((self.last, self.base), (self.base, self.last)):
            for how, change in changes.items():
                with self.subTest(folder=bad.name, how=how):
                    self.fresh()
                    self.put(bad, NEW)
                    self.put(good, OLD)
                    change(bad)
                    self.assertEqual(self.kept.counter(), OLD)
                    before = self.files()
                    self.refused(f"{bad} has to be a folder of root, and nobody else may write into it",
                                 self.kept.save_counter, NEW | {"number": 58})
                    self.assertEqual(self.files(), before)
                    (good / "counter.json").unlink()
                    self.refused(NOWHERE, self.kept.counter)


class Start(Trial):
    def test_the_generation(self):
        path = self.run_folder / "generation"
        self.assertIsNone(self.kept.generation())
        right = {b"2": 2, b"2\n": 2, b"9007199254740991": 9007199254740991}
        wrong = [
            b"", b"0", b"02", b"-2", b"+2", b" 2", b"2 ", b"2\n\n", b"2.0", b"two", b"9007199254740992", b"\xd9\xa2",
        ]
        for data in [*right, *wrong]:
            with self.subTest(data=data):
                path.write_bytes(data)
                self.assertEqual(self.kept.generation(), right.get(data))
        path.write_bytes(b"2")
        path.chmod(0o666)
        self.assertIsNone(self.kept.generation())
        shutil.rmtree(self.run_folder)
        self.assertIsNone(self.kept.generation())

    def at(self, clock, running, **words):
        """What now() says when the clock and the machine say this."""
        with (mock.patch.object(kept.time, "time", return_value=clock),
              mock.patch.object(kept.time, "clock_gettime", return_value=running) as asked):
            found = self.kept.now(**words)
        asked.assert_called_once_with(time.CLOCK_BOOTTIME)
        self.assertEqual(found.utcoffset().total_seconds(), 0)
        return found.timestamp()

    def test_a_clock_that_goes_on(self):
        self.assertEqual(self.at(NOON, 100.0), NOON)
        self.assertEqual(self.at(NOON + 60, 160.0), NOON + 60)

    def test_a_clock_that_is_held_or_set_back(self):
        self.at(NOON, 1000.0)
        self.assertEqual(self.at(NOON, 1300.0), NOON + 300)
        self.assertEqual(self.at(NOON - 86400, 1600.0), NOON + 600)
        for call in range(1, 1001):
            found = self.at(NOON, 1600.0 + 0.3 * call)
        self.assertAlmostEqual(found, NOON + 900, places=3)

    def test_a_clock_that_was_put_forward(self):
        self.at(NOON, 1000.0)
        self.assertEqual(self.at(NOON + 7200, 1060.0), NOON + 7200)
        self.assertEqual(self.at(NOON, 1120.0), NOON + 7260)

    def test_nothing_is_written_when_nobody_wants_it(self):
        self.at(NOON, 1000.0, keep=False)
        self.assertEqual(list(self.run_folder.iterdir()), [])
        self.at(NOON, 1000.0)
        before = (self.run_folder / "clock.json").read_bytes()
        self.assertEqual(self.at(NOON, 1300.0, keep=False), NOON + 300)
        self.assertEqual((self.run_folder / "clock.json").read_bytes(), before)

    def test_a_note_that_is_not_right(self):
        cases = [
            b"", b"no JSON", b"{}", b"null", b"[]", b"[" * 60000, b'{"clock": "noon", "running": 100}',
            b'{"clock": 1799150400}', b'{"clock": NaN, "running": 1}',
            b'{"clock": 1799150400, "running": true}', b'{"clock": Infinity, "running": 1}',
            b'{"clock": 1e99, "running": 1}',
        ]
        for data in cases:
            with self.subTest(data=data[:50]):
                (self.run_folder / "clock.json").write_bytes(data)
                self.assertEqual(self.at(NOON, 1000.0), NOON)

    def test_the_folder_is_made(self):
        self.run_folder.rmdir()
        self.assertEqual(self.at(NOON, 1000.0), NOON)
        self.assertEqual(self.at(NOON, 1300.0), NOON + 300)
