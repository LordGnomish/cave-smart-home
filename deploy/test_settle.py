"""What the start of the machine does with a command that was stopped, and what every later command waits for."""
import fcntl
import os

from deploy.release_trial import Line

SELECTED = "The last command was stopped, so %s is selected again."
SILENT = "the last command was stopped, %s is selected again, and it gives no sign of life"


class Settle(Line):
    def note(self):
        return (self.at / ".undo").exists()

    def settle(self, says=""):
        """`settle` ends with a 0 and says this."""
        self.assertEqual(self.good("settle").strip(), says)

    def versions_only(self):
        """The state without the notes and the pieces of the program, whose names begin with a point."""
        return {path: what for path, what in self.state().items() if "/." not in path}

    def stopped_take(self, written=False):
        """The very first `take` is stopped as soon as `now` leads to it, or as soon as its number is written down."""
        made = self.version("one")
        given, kept, step = self.take_input(made), self.keep(), 0
        while self.now() != made.name or (written and made.name not in self.taken()):
            step += 1
            self.back_to(kept)
            self.assertEqual(self.steps("take", given=given, number=step, when="after"), (-9, None))
        return made

    def test_a_stopped_put(self):
        self.stopped_put()
        old, new = self.chain[1].name, self.chain[2].name
        self.settle(SELECTED % old)
        first = self.state()
        self.assertEqual((self.now(), (self.at / new).exists(), self.note()), (old, False, True))
        self.settle(SELECTED % old)
        self.assertEqual(self.state(), first)
        self.good(*self.put_words(self.chain[2]))
        self.assertEqual((self.now(), self.note()), (new, False))

    def test_the_very_first_take(self):
        made = self.stopped_take()
        self.settle(SELECTED % "no version")
        self.assertEqual((self.now(), self.taken(), list(self.at.glob("[0-9a-f]*")), self.note()), (None, [], [], True))
        self.good("take", given=self.take_input(made))
        self.assertEqual((self.now(), self.taken(), self.note()), (made.name, [made.name], False))

    def test_a_take_that_had_come_to_its_end(self):
        made = self.stopped_take(written=True)
        before = self.versions_only()
        self.assertTrue(self.note())
        self.settle()
        self.assertEqual((self.state(), self.now(), self.note()), (before, made.name, False))

    def test_without_a_note(self):
        for seeds in ((), ("one", "two")):
            with self.subTest(seeds=seeds):
                self.there(*seeds)
                before = self.state()
                self.settle()
                self.assertEqual(self.state(), before)

    def test_a_note_that_does_not_fit(self):
        self.stopped_put()
        good = (self.at / ".undo").read_text()
        for text in ("{", good.replace(self.chain[1].name, "0" * 40)):
            (self.at / ".undo").write_text(text)
            before = self.state()
            for words in (["settle"], ["back"], ["last-was", "0" * 40], self.put_words(self.chain[2])):
                with self.subTest(text=text[:9], command=words[0]):
                    done = self.call(*words, given=b"yes\n")
                    self.assertEqual((done.code, ".undo does not fit" in done.says), (1, True), done.says)
                    self.assertEqual(self.state(), before)

    def test_another_command_is_at_work(self):
        self.stopped_put()
        before = self.state()
        with (self.at / ".release.lock").open("rb+") as lock:
            fcntl.flock(lock, fcntl.LOCK_EX)
            self.settle()
        self.assertEqual(self.state(), before)

    def test_it_starts_and_stops_nothing(self):
        said = self.root / "said"
        self.stopped_put()
        self.systemctl = self.root / "systemctl"
        self.systemctl.write_text(f"#!/bin/sh\necho \"$*\" >> {said}\n")
        os.chmod(self.systemctl, 0o700)
        self.settle(SELECTED % self.chain[1].name)
        self.assertFalse(said.exists())
        self.good("back")
        self.assertIn("restart house.service hue-reader.service", said.read_text())

    def test_it_is_stopped_itself_or_the_disk_fails(self):
        self.stopped_put()
        stopped, old = self.keep(), self.chain[1].name
        _, steps = self.steps("settle")
        right = self.state()
        failed = 0
        for step in range(1, steps + 1):
            for when in ("before", "after", "fails"):
                with self.subTest(step=step, when=when):
                    self.back_to(stopped)
                    end, _ = self.steps("settle", number=step, when=when)
                    # The first step makes the folder of the versions, which is there. So a fault does not matter to it.
                    self.assertEqual(end, -9 if when != "fails" else 0 if step == 1 else 1)
                    failed += end == 1
                    self.assertTrue(self.note())
                    self.settle(SELECTED % old)
                    self.assertEqual(self.state(), right)
        self.assertGreater(failed, 5)

    def test_nothing_goes_on_before_the_version_of_before_answers(self):
        self.stopped_put()
        stopped, old = self.keep(), self.chain[1].name
        self.dead = {old}
        words = {"put": self.put_words(self.version("four")), "back": ["back"], "take": ["take"],
                 "last-was": ["last-was", old]}
        for settled in (False, True):
            for name, command in words.items():
                with self.subTest(command=name, settled=settled):
                    self.back_to(stopped)
                    if settled:
                        self.settle(SELECTED % old)
                    for _ in range(2):
                        done = self.call(*command, given=b"yes\n")
                        self.assertEqual((done.code, SILENT % old in done.says), (1, True), done.says)
                        self.assertEqual((self.now(), self.taken(), self.note()), (old, [], True))
        self.dead = set()
        self.good(*words["put"])
        self.assertEqual((self.now(), self.note()), (self.chain[3].name, False))

    def test_the_disk_fails_on_the_way_back(self):
        kept = self.stopped_put()
        stopped = self.keep()
        _, steps = self.steps("back")
        right = self.versions_only()
        self.back_to(kept)
        before = self.versions_only()
        held = 0
        for step in range(1, steps + 1):
            with self.subTest(step=step):
                self.back_to(stopped)
                end, _ = self.steps("back", number=step, when="fails")
                self.check_folders()
                held += self.note()
                if not self.note():  # Either nothing has begun yet after the way back, or everything is done.
                    self.assertIn(self.versions_only(), (before, right))
                self.assertEqual(end, 0 if step == 1 else 1)
                self.good("back")
        self.assertGreater(held, 10)

    def test_shows_changes_nothing_while_there_is_a_note(self):
        made = self.version("one")
        given, kept = self.take_input(made), self.keep()
        _, steps = self.steps("take", given=given)
        noted = 0
        for step in range(1, steps + 1):
            self.back_to(kept)
            self.steps("take", given=given, number=step, when="after")
            before = self.state()
            if self.note():
                noted += 1
                self.assertIn("goes back to no version.", self.good("shows"))
                self.assertEqual(self.state(), before, step)
        self.assertGreater(noted, 5)

    def test_the_owner_names_the_last_one_after_a_stopped_take(self):
        self.there("one", taken=True)
        old, made = self.chain[0].name, self.version("two")
        given, kept, step = self.take_input(made), self.keep(), 0
        while self.now() != made.name:
            step += 1
            self.back_to(kept)
            self.steps("take", given=given, number=step, when="after")
        self.good("last-was", made.name, given=b"yes\n")
        self.assertEqual((self.now(), self.taken(), self.note()), (old, [made.name], False))
