"""deploy/left.py: each thing that somebody changes by hand is said in one sentence, and nothing else is."""
import json
import os
import shutil
import struct
import tempfile
import unittest
from pathlib import Path
from unittest import mock

from deploy import left

ZERO, FIRST, SECOND, THIRD = "0" * 40, "1" * 40, "2" * 40, "3" * 40
NO_LIST = "there is no list of what the last command has left"
NOBODY = 2 ** 32 - 1
# An access list for the user 1000 that leaves the rights 0644 as they are.
ACCESS = struct.pack("<I" + "HHI" * 5, 2, 1, 6, NOBODY, 2, 4, 1000, 4, 4, NOBODY, 16, 4, NOBODY, 32, 4, NOBODY)


@unittest.skipUnless(os.geteuid() == 0, "these tests need root")
class Left(unittest.TestCase):
    def setUp(self):
        self.addCleanup(os.umask, os.umask(0o022))
        folder = tempfile.TemporaryDirectory(prefix="left-test-")
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)
        self.last, self.base = self.root / "last", self.root / "base"
        self.last.mkdir()
        self.base.mkdir()
        self.reset()

    def reset(self):
        for path in self.base.iterdir():
            self.take_away(path)
        self.make_version(FIRST)
        self.make_version(SECOND)
        self.lead(SECOND, FIRST)
        left.write(self.last, self.base)

    def take_away(self, path):
        if path.is_dir() and not path.is_symlink():
            shutil.rmtree(path)
        else:
            path.unlink(missing_ok=True)

    def make_version(self, name):
        folder = self.base / name
        self.take_away(folder)
        (folder / "panel" / "_app").mkdir(parents=True)
        for path in ("house", "panel/index.html", "panel/_app/first.js", "panel/_app/second.js"):
            (folder / path).write_text(f"{path}\n")
        (folder / "house").chmod(0o755)
        return folder

    def lead(self, now, before):
        for name, target in (("now", now), ("before", before)):
            self.take_away(self.base / name)
            (self.base / name).symlink_to(target)

    def says(self, *sentences, moves=None):
        self.assertEqual(list(left.look(self.last, self.base, moves)), list(sentences))

    def on_the_disk(self):
        """The number and the times of everything. When it was last used counts only for the files of the versions."""
        found = {}
        for path in self.root.rglob("*"):
            info = path.lstat()
            used = info.st_atime_ns if path.is_file() and path.is_relative_to(self.base) else None
            found[path] = info.st_ino, info.st_mtime_ns, info.st_ctime_ns, used
        return found

    def test_nothing_has_changed(self):
        own = (".undo", ".release.lock", ".offer.lock", "counter.json", ".counter.json.new", ".staging-7", ".switch-7",
               ".first-take")
        for name in own:
            (self.base / name).write_text("x")
        for name in (".waiting", ".incoming-7"):
            (self.base / name).mkdir()
        for path in self.root.rglob("*"):
            if path.is_file():
                os.utime(path, (1, 2))  # So that each reading would leave a new time of the last use.
        before = self.on_the_disk()
        self.says()
        self.assertEqual(self.on_the_disk(), before)

    def test_one_change_of_each_kind(self):
        folder = self.base / SECOND
        house, app, first = folder / "house", folder / "panel" / "_app", folder / "panel" / "_app" / "first.js"
        cases = [
            ("house has other content", lambda: house.write_text("horse\n")),  # As long as before.
            ("house has other rights", lambda: house.chmod(0o4755)),
            ("house belongs to another user", lambda: os.chown(house, 1234, -1)),
            ("house belongs to another group", lambda: os.chown(house, -1, 1234)),
            ("panel/_app/first.js has another access list",
             lambda: os.setxattr(first, "system.posix_acl_access", ACCESS)),
            ("panel/_app has other rights", lambda: app.chmod(0o777)),
            (". belongs to another user", lambda: os.chown(folder, 1234, -1)),
            ("panel/_app/first.js is gone", first.unlink),
            ("panel/_app is gone", lambda: shutil.rmtree(app)),
            ("panel/more is new", lambda: (folder / "panel" / "more").touch()),
            ("panel/copy is new", lambda: shutil.copytree(app, folder / "panel" / "copy")),
            ("house is something else now",
             lambda: (shutil.move(house, self.last), house.symlink_to(self.last / "house"))),
            ("house is something else now", lambda: (house.unlink(), os.mkfifo(house))),
            ("house is something else now", lambda: (house.unlink(), house.mkdir())),
            ("panel/_app is something else now", lambda: (shutil.rmtree(app), app.touch())),
            (". is something else now", lambda: (shutil.rmtree(folder), folder.symlink_to(FIRST))),
        ]
        for sentence, change in cases:
            with self.subTest(sentence):
                self.make_version(SECOND)
                change()
                self.says(f"{SECOND}: {sentence}")

    def test_two_changes_and_a_link(self):
        house, link = self.base / SECOND / "house", self.base / SECOND / "link"
        house.write_text("another house\n")
        house.chmod(0o600)
        self.says(f"{SECOND}: house has other rights", f"{SECOND}: house has other content")
        panel = self.make_version(SECOND) / "panel"
        (panel / "_app").rename(panel / "_apple")
        self.says(f"{SECOND}: panel/_app is gone", f"{SECOND}: panel/_apple is new")
        self.make_version(SECOND)
        link.symlink_to("house")
        left.write(self.last, self.base, SECOND)
        link.unlink()
        link.symlink_to("panel")
        self.says(f"{SECOND}: link has other content")

    def test_the_two_links(self):
        behind = "and the last command has left it at"
        self.lead(FIRST, SECOND)
        self.says(f"now leads to {FIRST}, {behind} {SECOND}", f"before leads to {SECOND}, {behind} {FIRST}")
        self.lead(SECOND, FIRST)
        (self.base / "before").unlink()
        self.says(f"before leads to nothing, {behind} {FIRST}")
        (self.base / "before").touch()
        self.says(f"before leads to something that is no link, {behind} {FIRST}")
        (self.base / "before").unlink()
        left.write(self.last, self.base)
        self.says()
        (self.base / "before").symlink_to("a\nb")
        self.says(f"before leads to 'a\\nb', {behind} nothing")

    def test_everything_in_its_order(self):
        (self.base / "before").unlink()
        (self.base / "more").touch()
        (self.base / FIRST / "house").chmod(0o700)
        shutil.rmtree(self.base / SECOND)
        self.make_version(THIRD)
        self.make_version(ZERO)
        by_hand = "is a version that no command has brought"
        self.says(f"before leads to nothing, and the last command has left it at {FIRST}",
                  "more does not belong into the folder of the versions", f"{ZERO} {by_hand}",
                  f"{FIRST}: house has other rights", f"{SECOND} is gone", f"{THIRD} {by_hand}")

    def test_a_command_that_has_not_seen_its_end(self):
        self.make_version(THIRD)
        self.lead(THIRD, SECOND)
        self.says(moves=THIRD)
        shutil.rmtree(self.base / THIRD)
        self.says(moves=THIRD)
        (self.base / FIRST / "house").chmod(0o700)
        self.says(f"{FIRST}: house has other rights", moves=THIRD)

    def test_the_next_command_makes_nothing_right(self):
        (self.base / FIRST / "house").chmod(0o700)
        self.make_version(THIRD)
        left.write(self.last, self.base, THIRD)
        self.says(f"{FIRST}: house has other rights")
        shutil.rmtree(self.base / FIRST)
        left.write(self.last, self.base)
        self.lead(SECOND, FIRST)
        self.says()

    def test_a_version_that_is_brought_again(self):
        (self.make_version(SECOND) / "house").write_text("a new house\n")
        left.write(self.last, self.base, SECOND)
        self.says()

    def test_no_list(self):
        path = self.last / "left.json"
        good = path.read_bytes()
        no_versions = json.dumps(json.loads(good) | {"versions": []}).encode()
        cases = [b"", b"[]", b"{}", b'{"versions": {}}', no_versions, good[:-9], b"[" * 60000]
        for data in cases:
            with self.subTest(data=data[:20]):
                path.write_bytes(data)
                self.says(NO_LIST)
        path.write_bytes(good)
        path.chmod(0o666)
        self.says(NO_LIST)
        path.unlink()
        self.says(NO_LIST)
        left.write(self.last, self.base)
        self.says()

    def test_names_that_could_say_something(self):
        names = ["a\nb", "a\x1b[1mb", "\u03b1", os.fsdecode(b"\xff")]
        for name in names:
            (self.base / name).touch()
            (self.base / SECOND / name).touch()
        self.says(*(f"{ascii(name)} does not belong into the folder of the versions" for name in names),
                  *(f"{SECOND}: {ascii(name)} is new" for name in names))

    def test_another_folder(self):
        folder = self.root / "other"
        (folder / "inside").mkdir(parents=True)
        (folder / "file").write_text("one\n")
        (folder / "link").symlink_to("file")
        tree = left.read_tree(folder)
        self.assertEqual(set(tree), {".", "inside", "file", "link"})
        self.assertEqual(json.loads(json.dumps(tree)), tree)
        self.assertEqual(list(left.differences(tree, left.read_tree(folder))), [])
        (folder / "file").write_text("two\n")
        self.assertEqual(list(left.differences(tree, left.read_tree(folder))), ["file has other content"])

    def test_what_goes_away_meanwhile(self):
        listdir = os.listdir

        def one_more(path):
            return listdir(path) + ["gone"] * Path(path).is_relative_to(self.base / FIRST)

        with mock.patch.object(left.os, "listdir", one_more):
            self.says()
