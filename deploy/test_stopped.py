"""What a stopped `put`, `take` or `back` has left goes back first. Each is stopped before and after every step."""
import hashlib
import json
import re

from deploy.release_trial import Trial
from deploy.release_trial import Version
from deploy.release_trial import pack

COMMIT = re.compile(r"[0-9a-f]{40}")


class Stopped(Trial):
    def setUp(self):
        super().setUp()
        self.dead, self.versions, self.chain = set(), {}, []

    def status(self):
        return 500 if self.now() in self.dead else 401

    def now(self):
        link = self.at / "now"
        return link.readlink().name if link.is_symlink() else None

    def version(self, seed):
        """The next version. Its commit comes after the one of the version before it."""
        made = Version(seed)
        made.content, made.name = made.commit(self.chain[-1:] and [self.chain[-1].name])
        parts = {"house": "house", "hue-reader": "hue-reader", "panel/index.html": "panel"}
        made.files = {path: f"{word} {seed}\n" for path, word in parts.items()}
        self.chain.append(made)
        self.versions[made.name] = made
        return made

    def put_words(self, made):
        words = ["put", made.name]
        for part, data in (("programs", made.programs), ("panel", made.panel)):
            path = self.root / f"{part}-{made.name}.tar.gz"
            path.write_bytes(data)
            words += [path, hashlib.sha256(data).hexdigest()]
        return words

    def take_input(self, made):
        commits = [one.content for one in self.chain[:self.chain.index(made) + 1]][-2:]
        return pack(made.parts(*reversed(commits)).items())

    def there(self, *seeds, taken=False):
        """These versions are put or taken, one after the other."""
        for seed in seeds:
            made = self.version(seed)
            if taken:
                self.good("take", given=self.take_input(made))
            else:
                self.good(*self.put_words(made))

    def check_folders(self):
        """Each folder with the name of a commit is whole."""
        for path in self.at.iterdir():
            if COMMIT.fullmatch(path.name):
                files = [file for file in path.rglob("*") if file.is_file()]
                found = {file.relative_to(path).as_posix(): file.read_text() for file in files}
                self.assertEqual(found, self.versions[path.name].files)

    def stop_each(self, words, to, end, given=b""):
        """Stops this command at each step. After that the same command ends where it ends without a stop."""
        kept, was = self.keep(), self.now()
        ended, steps = self.steps(*words, given=given)
        self.assertEqual(ended, end)
        right = self.state()
        for step in range(1, steps + 1):
            for when in ("before", "after"):
                with self.subTest(step=step, when=when):
                    self.back_to(kept)
                    self.assertEqual(self.steps(*words, given=given, number=step, when=when), (-9, None))
                    self.assertIn(self.now(), {was, to})
                    self.check_folders()
                    was_here = words[0] == "take" and to in self.taken()
                    if self.state() != right:
                        again, _ = self.steps(*words, given=given)
                        self.assertEqual(again, 1 if was_here else end)
                        self.assertEqual(self.state(), right)

    def test_put_of_a_version_that_answers(self):
        self.there("one", "two", "three")
        made = self.version("four")
        self.stop_each(self.put_words(made), made.name, 0)

    def test_put_of_a_version_that_does_not_answer(self):
        self.there("one", "two")
        made = self.version("three")
        self.dead = {made.name}
        self.stop_each(self.put_words(made), made.name, 1)

    def test_put_of_the_version_before(self):
        self.there("one", "two")
        self.stop_each(self.put_words(self.chain[0]), self.chain[0].name, 0)

    def test_put_of_the_version_before_that_does_not_answer(self):
        self.there("one", "two")
        self.dead = {self.chain[0].name}
        self.stop_each(self.put_words(self.chain[0]), self.chain[0].name, 1)

    def test_the_very_first_put_that_does_not_answer(self):
        made = self.version("one")
        self.dead = {made.name}
        self.stop_each(self.put_words(made), made.name, 1)

    def test_back_to_a_version_that_answers(self):
        self.there("one", "two")
        self.stop_each(["back"], self.chain[0].name, 0)

    def test_back_to_a_version_that_does_not_answer(self):
        self.there("one", "two")
        self.dead = {self.chain[0].name}
        self.stop_each(["back"], self.chain[0].name, 1)

    def test_the_very_first_take(self):
        made = self.version("one")
        self.stop_each(["take"], made.name, 0, self.take_input(made))

    def test_the_very_first_take_that_does_not_answer(self):
        made = self.version("one")
        self.dead = {made.name}
        self.stop_each(["take"], made.name, 1, self.take_input(made))

    def goes_back(self, words, given=b""):
        """Stops this command after each step. A `take` that gets nothing to read then only puts back what was there."""
        kept, before = self.keep(), self.state()
        _, steps = self.steps(*words, given=given)
        end = self.now()
        for step in range(1, steps + 1):
            with self.subTest(step=step):
                self.back_to(kept)
                self.assertEqual(self.steps(*words, given=given, number=step, when="after"), (-9, None))
                self.assertEqual(self.steps("take")[0], 1)
                self.assertFalse((self.at / ".first-take").exists())
                self.assertFalse((self.at / ".undo").exists())
                # The next `take` writes over this one file, whatever is in it.
                left = {path: what for path, what in self.state().items() if not path.endswith("/.taken-new")}
                if self.now() != end:
                    self.assertEqual(left, before)
        return steps

    def test_a_very_first_take_goes_back_to_nothing(self):
        made = self.version("one")
        self.assertGreater(self.goes_back(["take"], self.take_input(made)), 20)

    def test_a_put_of_the_version_before_goes_back_to_both(self):
        self.there("one", "two")
        self.assertGreater(self.goes_back(self.put_words(self.chain[0])), 20)

    def test_the_note_names_a_version_that_would_go_away(self):
        """`before` leads to the oldest one, and three newer ones will be there."""
        self.there("one", "two")
        self.good("back")
        self.there("three")
        made = self.version("four")
        self.stop_each(self.put_words(made), made.name, 0)
        self.assertEqual(self.now(), made.name)

    def test_a_third_take(self):
        self.there("one", "two", taken=True)
        made = self.version("three")
        self.stop_each(["take"], made.name, 0, self.take_input(made))

    def stopped_put(self):
        """Two versions are there, and the put of a third one is stopped as soon as `now` leads to it.

        Gives back what was there before."""
        self.there("one", "two")
        kept, made = self.keep(), self.version("three")
        words, step = self.put_words(made), 0
        while self.now() != made.name:
            step += 1
            self.back_to(kept)
            self.assertEqual(self.steps(*words, number=step, when="after"), (-9, None))
        return kept

    def test_another_command_after_a_stopped_one(self):
        kept = self.stopped_put()
        says = self.good("shows")
        self.assertIn("The last command was stopped.", says)
        self.assertIn(f"goes back to {self.chain[1].name}.", says)
        self.good("back")
        found = self.state()
        self.back_to(kept)
        self.good("back")
        self.assertEqual(found, self.state())

    def test_the_way_back_is_stopped_too(self):
        kept = self.stopped_put()
        middle = self.keep()
        _, steps = self.steps("back")
        right = self.state()
        self.back_to(kept)
        self.good("back")
        self.assertEqual(right, self.state())
        for step in range(1, steps + 1):
            with self.subTest(step=step):
                self.back_to(middle)
                self.assertEqual(self.steps("back", number=step, when="after"), (-9, None))
                self.check_folders()
                if self.state() != right:
                    self.assertEqual(self.steps("back")[0], 0)
                self.assertEqual(self.state(), right)

    def test_a_note_that_does_not_fit(self):
        self.there("one", "two")
        made = self.version("three")
        words, given = self.put_words(made), self.take_input(made)
        newest = self.chain[1].name
        right = {"command": "put", "now": newest, "before": None, "to": self.chain[2].name, "made": True}
        others = [{"more": 1}, {"now": "e" * 40}, {"before": "e" * 40}, {"to": None}, {"to": "../x"}, {"made": 1},
                  {"command": "shows"}]
        fields = [right | other for other in others]
        fields.append({name: value for name, value in right.items() if name != "made"})
        notes = ["{", "[]", *map(json.dumps, fields)]
        for note in notes:
            with self.subTest(note=note):
                (self.at / ".undo").write_text(note)
                before = self.state()
                for done in (self.call(*words), self.call("back"), self.call("take", given=given)):
                    self.assertEqual(done.code, 1, done.says)
                    self.assertIn(".undo does not fit what lies here", done.says)
                    self.assertEqual(self.state(), before)
                self.assertIn(".undo does not fit what lies here.", self.good("shows"))

    def test_the_programs_are_started_anew(self):
        self.stopped_put()
        log, script = self.root / "systemctl.log", self.root / "systemctl"
        script.write_text(f"#!/bin/sh\necho \"$@\" >> {log}\n")
        script.chmod(0o755)
        self.systemctl = script
        done = self.call("take")
        self.assertEqual(done.code, 1, done.says)
        self.assertIn(f"The last command was stopped, so {self.chain[1].name} is selected again.", done.says)
        self.assertIn("restart house.service hue-reader.service", log.read_text())
        self.assertEqual(self.now(), self.chain[1].name)
