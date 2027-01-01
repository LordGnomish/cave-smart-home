"""What a stopped `put` or `back` has left goes back first. Each is stopped before and after every step."""
import json
from pathlib import Path

from deploy import left
from deploy.release_trial import Line


class Stopped(Line):
    def setUp(self):
        super().setUp()
        self.written = str(self.last / "left.json")

    def the_list_is_right(self):
        """What the last command has written down is what lies here. Before the first one there is no list."""
        if self.now() or Path(self.written).exists():
            self.assertEqual(list(left.look(self.last, self.at)), [])

    def stop_each(self, words, to, end):
        """Stops this command at each step. After that the same command ends where it ends without a stop."""
        kept, was = self.keep(), self.now()
        ended, steps = self.steps(*words)
        self.assertEqual(ended, end)
        right = self.state()
        for step in range(1, steps + 1):
            for when in ("before", "after"):
                with self.subTest(step=step, when=when):
                    self.back_to(kept)
                    self.assertEqual(self.steps(*words, number=step, when=when), (-9, None))
                    self.assertIn(self.now(), {was, to})
                    self.check_folders()
                    if self.state() != right:
                        self.assertEqual(self.steps(*words)[0], end)
                        self.assertEqual(self.state(), right)
                    self.the_list_is_right()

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

    def test_the_very_first_put(self):
        made = self.version("one")
        self.stop_each(self.put_words(made), made.name, 0)

    def goes_back(self, words):
        """Stops this command after each step. A `yes` that is refused then only puts back what was there."""
        kept, before = self.keep(), self.state()
        _, steps = self.steps(*words)
        end = self.now()
        for step in range(1, steps + 1):
            with self.subTest(step=step):
                self.back_to(kept)
                self.assertEqual(self.steps(*words, number=step, when="after"), (-9, None))
                self.assertEqual(self.refused_yes().code, 1)
                self.assertFalse((self.at / ".undo").exists())
                self.the_list_is_right()
                if self.now() != end:
                    found = self.state()
                    if self.written not in before:  # Nothing was here before, and now that is written down.
                        found.pop(self.written, None)
                    self.assertEqual(found, before)
        return steps

    def test_a_very_first_put_goes_back_to_nothing(self):
        self.assertGreater(self.goes_back(self.put_words(self.version("one"))), 20)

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

    def test_another_command_after_a_stopped_one(self):
        kept = self.stopped_put()
        says = self.good("shows")
        self.assertIn("The last command did not come to a good end.", says)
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
        words = self.put_words(made)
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
                for done in (self.call(*words), self.call("back"), self.refused_yes()):
                    self.assertEqual(done.code, 1, done.says)
                    self.assertIn(".undo does not fit what lies here", done.says)
                    self.assertEqual(self.state(), before)
                self.assertIn(".undo does not fit what lies here.", self.good("shows"))

    def test_the_programs_are_started_anew(self):
        self.stopped_put()
        self.said()
        done = self.refused_yes()
        self.assertEqual(done.code, 1, done.says)
        self.assertIn(f"did not come to a good end, so {self.chain[1].name} is selected again.", done.says)
        self.assertIn("restart house.service hue-reader.service", self.said())
        self.assertEqual(self.now(), self.chain[1].name)
