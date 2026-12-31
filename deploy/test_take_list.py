"""house_release.py take: the list of the commits that were here, the very first version, and one command at a time."""
import os
import re
import sys
import time
from pathlib import Path

from deploy.release_trial import Trial
from deploy.release_trial import Version
from deploy.release_trial import pack
from security.run_program import running_program

AFTER = "this commit does not come after the last one that was here"
MISSING = "the list of the commits that were here is missing, and the owner has to say which one was the last"
FOLDER = "the folder of the list has to belong to root, and nobody else may write into it"
BUSY = "another command of this program is at work"
# Another program that reads its input out of a pipe with a name, so that it can be made to wait for it.
WAITS = "import os, sys; os.dup2(os.open(sys.argv[1], os.O_RDONLY), 0); os.execv(sys.argv[2], sys.argv[2:])"


class TakeList(Trial):
    def setUp(self):
        super().setUp()
        self.version = Version()
        self.first, self.h1 = self.version.commit([], "first")
        self.second, self.h2 = self.version.commit([self.h1], "second")
        self.third, self.h3 = self.version.commit([self.h2], "third")
        self.list = self.last / "taken"

    def comes(self, *commits):
        done = self.take(self.version.parts(*commits))
        self.assertEqual(done.code, 0, done.says)

    def refused(self, sentence, done):
        self.assertEqual(done.code, 1, done.says)
        self.assertIn(sentence, done.says)

    def test_a_machine_out_of_a_backup(self):
        self.comes(self.first)
        self.comes(self.second, self.first)
        (self.at / "now").unlink()
        (self.at / "now").symlink_to(self.h1)
        older, _ = self.version.commit([self.h1], "never here, and older than the newest one")
        self.refused(AFTER, self.take(self.version.parts(older, self.first)))
        self.assertEqual(self.taken(), [self.h1, self.h2])
        self.comes(self.third, self.second)
        self.assertEqual(self.taken(), [self.h1, self.h2, self.h3])

    def test_a_list_that_does_not_count(self):
        def link():
            self.list.rename(self.root / "elsewhere")
            self.list.symlink_to(self.root / "elsewhere")

        cases = {
            "it is gone": self.list.unlink,
            "it is empty": lambda: self.list.write_text(""),
            "it is a link": link,
            "it has two names": lambda: os.link(self.list, self.root / "second name"),
            "it belongs to somebody else": lambda: os.chown(self.list, 1000, 1000),
            "others can write it": lambda: self.list.chmod(0o666),
            "something else stands in it": lambda: self.list.write_text("not a commit\n"),
        }
        newest, number = self.first, self.h1
        self.comes(newest)
        for name, change in cases.items():
            with self.subTest(case=name):
                change()
                after, its_number = self.version.commit([number], name)
                before = self.state()
                self.refused(MISSING, self.take(self.version.parts(after, newest)))
                for word in (b"no\n", b"y\n", b"\n", b""):
                    self.refused("not confirmed", self.call("last-was", number, given=word))
                self.assertEqual(self.state(), before)
                self.good("last-was", number, given=b"yes\n")
                self.assertEqual(self.taken(), [number])
                self.comes(after, newest)
                self.assertEqual(self.taken(), [number, its_number])
                newest, number = after, its_number

    def test_the_owner_says_which_one_was_the_last(self):
        self.comes(self.first)
        self.comes(self.second, self.first)
        self.good("last-was", self.h1, given=b"yes\n")
        self.assertEqual(self.taken(), [self.h1])

    def test_the_folder_of_the_list(self):
        def link():
            self.last.rename(self.root / "moved")
            self.last.symlink_to(self.root / "moved")

        cases = {
            "it belongs to somebody else": (lambda: os.chown(self.last, 1000, 1000), lambda: os.chown(self.last, 0, 0)),
            "others can write into it": (lambda: self.last.chmod(0o777), lambda: self.last.chmod(0o755)),
            "it is a link": (link, lambda: (self.last.unlink(), (self.root / "moved").rename(self.last))),
            "it is not there": (lambda: self.last.rename(self.root / "x"), lambda: (self.root / "x").rename(self.last)),
        }
        self.comes(self.first)
        for name, (breaks, repairs) in cases.items():
            with self.subTest(case=name):
                breaks()
                before = self.state(), os.path.lexists(self.last)
                self.refused(FOLDER, self.take(self.version.parts(self.second, self.first)))
                self.refused(FOLDER, self.call("last-was", self.h1, given=b"yes\n"))
                self.assertEqual((self.state(), os.path.lexists(self.last)), before)
                repairs()
        self.comes(self.second, self.first)

    def test_a_stop_at_each_step(self):
        """At any moment the version that runs is whole, the list fits it, and one more command repairs the rest."""
        self.comes(self.first)
        self.comes(self.second, self.first)
        given = pack(self.version.parts(self.third, self.second).items())
        start = self.keep()
        end, steps = self.steps("take", given=given)
        self.assertEqual(end, 0)
        self.assertGreater(steps, 20)
        right, old = self.state(), [self.h1, self.h2]
        for number in range(1, steps + 1):
            for when in ("before", "after"):
                with self.subTest(step=number, when=when):
                    self.back_to(start)
                    stopped = self.steps("take", given=given, number=number, when=when)
                    self.assertEqual(stopped, (-9, None))
                    now, taken = (self.at / "now").readlink().name, self.taken()
                    self.assertIn((now, taken), [(self.h2, old), (self.h3, old), (self.h3, [*old, self.h3])])
                    self.assertEqual(self.files(now), self.files(self.h1))
                    if self.h3 not in taken:
                        self.comes(self.third, self.second)
                    self.assertEqual(self.shown(), {self.h1, self.h2, self.h3})
                    self.assertEqual(self.state(), right)

    def files(self, name):
        """What lies in a version. All three have the same bytes here, because only the commit is another one."""
        folder = self.at / name
        return {str(path.relative_to(folder)): path.read_bytes() for path in folder.rglob("*") if path.is_file()}

    def test_the_very_first_one_without_a_sign_of_life(self):
        self.answer = 500
        done = self.take(self.version.parts(self.first))
        self.refused("sudo -u house /opt/house/now/house first /etc/house/settings.json", done)
        self.assertIn("systemctl start house.service hue-reader.service", done.says)
        self.assertEqual((self.at / "now").readlink().name, self.h1)
        self.assertEqual(self.shown(), {self.h1})
        self.assertFalse(self.list.exists())
        self.answer = 401
        for _ in range(2):
            self.assertEqual(self.shown(), {self.h1})
            self.assertEqual(self.taken(), [self.h1])
        self.comes(self.second, self.first)

    def test_the_very_first_one_that_lives(self):
        self.comes(self.first)
        self.assertEqual(self.taken(), [self.h1])

    def locked(self):
        lock = self.at / ".release.lock"
        return lock.exists() and bool(re.search(rf"FLOCK .*:{lock.stat().st_ino} ", Path("/proc/locks").read_text()))

    def test_a_second_command_while_the_first_one_waits_for_its_input(self):
        pipe = self.root / "input"
        os.mkfifo(pipe)
        with running_program([sys.executable, "-c", WAITS, str(pipe), *self.command("take")]) as first:
            with pipe.open("wb") as given:
                end = time.monotonic() + 20
                while not self.locked() and time.monotonic() < end:
                    time.sleep(0.05)
                for words in (["shows"], ["back"], ["last-was", self.h1]):
                    self.refused(BUSY, self.call(*words, given=b"yes\n"))
                given.write(pack(self.version.parts(self.first).items()))
            self.assertEqual(first.wait(timeout=60), 0)
        self.assertEqual(self.taken(), [self.h1])
