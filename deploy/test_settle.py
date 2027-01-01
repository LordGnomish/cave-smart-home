"""What the start of the machine does with a command that was stopped, and what every later command waits for."""
from deploy.release_trial import Line

SELECTED = "The last command did not come to a good end, so %s is selected again."
SILENT = "the last command did not come to a good end, %s is selected again, and it gives no sign of life"


class Settle(Line):
    def settle(self, says=""):
        """`settle` ends with a 0 and says this."""
        self.assertEqual(self.good("settle").strip(), says)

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

    def test_the_very_first_put(self):
        made = self.version("one")
        words, kept, step = self.put_words(made), self.keep(), 0
        while self.now() != made.name:
            step += 1
            self.back_to(kept)
            self.assertEqual(self.steps(*words, number=step, when="after"), (-9, None))
        self.settle(SELECTED % "no version")
        self.assertEqual((self.now(), list(self.at.glob("[0-9a-f]*")), self.note()), (None, [], True))
        self.good(*words)
        self.assertEqual((self.now(), self.note()), (made.name, False))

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
            for words in (["settle"], ["back"], ["yes", 1, "0" * 64], self.put_words(self.chain[2])):
                with self.subTest(text=text[:9], command=words[0]):
                    done = self.call(*words)
                    self.assertEqual((done.code, ".undo does not fit" in done.says), (1, True), done.says)
                    self.assertEqual(self.state(), before)

    def test_it_starts_and_stops_nothing(self):
        self.stopped_put()
        self.said()
        self.settle(SELECTED % self.chain[1].name)
        self.assertEqual(self.said(), [])
        self.good("back")
        self.assertIn("restart house.service hue-reader.service", self.said())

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
        words = {"put": self.put_words(self.version("four")), "back": ["back"], "yes": ["yes", 1, "0" * 64]}
        for settled in (False, True):
            for name, command in words.items():
                with self.subTest(command=name, settled=settled):
                    self.back_to(stopped)
                    if settled:
                        self.settle(SELECTED % old)
                    for _ in range(2):
                        done = self.call(*command)
                        self.assertEqual((done.code, SILENT % old in done.says), (1, True), done.says)
                        self.assertEqual((self.now(), self.note()), (old, True))
        self.dead = set()
        self.good(*words["put"])
        self.assertEqual((self.now(), self.note()), (self.chain[3].name, False))

    def test_the_disk_fails_on_the_way_back(self):
        """Only a list that cannot be written stops nothing, and then the command says so."""
        kept = self.stopped_put()
        stopped = self.keep()
        _, steps = self.steps("back")
        right = self.versions_only()
        self.back_to(kept)
        before = self.versions_only()
        held, lists = 0, 0
        for step in range(1, steps + 1):
            with self.subTest(step=step):
                self.back_to(stopped)
                done = self.call("back", number=step, when="fails")
                self.check_folders()
                held += self.note()
                if not self.note():  # Either nothing has begun yet after the way back, or everything is done.
                    self.assertIn(self.versions_only(), (before, right))
                no_list = "What this command leaves cannot be written down" in done.says
                self.assertEqual(done.code, 0 if step == 1 or no_list else 1, done.says)
                lists += no_list
                self.good("back")
        self.assertGreater(held, 10)
        self.assertEqual(lists, 6)  # The list of the way back and the one of the command, each with three steps.

    def test_shows_changes_nothing_while_there_is_a_note(self):
        words, kept = self.put_words(self.version("one")), self.keep()
        _, steps = self.steps(*words)
        noted = 0
        for step in range(1, steps + 1):
            self.back_to(kept)
            self.steps(*words, number=step, when="after")
            before = self.state()
            if self.note():
                noted += 1
                self.assertIn("goes back to no version.", self.good("shows"))
                self.assertEqual(self.state(), before, step)
        self.assertGreater(noted, 5)
