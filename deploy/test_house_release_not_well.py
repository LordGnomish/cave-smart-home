"""What house_release.py does with a version that is not well, and how often it starts and asks for that."""
import time

from deploy.release_trial import ENDPOINT
from deploy.release_trial import Trial
from deploy.release_trial import Version

A, B, C = "a" * 40, "b" * 40, "c" * 40


class NotWell(Trial):
    def setUp(self):
        super().setUp()
        self.says("401")

    def says(self, status):
        (self.root / "answer").write_text(status)

    def status(self):
        return int((self.root / "answer").read_text())

    def starts(self, times, done):
        """This often both programs were started anew since the last look, and only then was the house asked."""
        both = [f"{word} house.service hue-reader.service" for word in ("reset-failed", "restart")]
        self.assertEqual(self.said(), both * times)
        self.assertEqual(set(self.house.asked), {ENDPOINT} if times else set())
        self.house.asked.clear()
        return done

    def install(self, name):
        done = self.starts(1, self.put(name, Version(name)))
        self.assertEqual(done.code, 0, done.says)
        self.assertEqual((self.at / "now").readlink().name, name)

    def goes_back(self, name, plan, sentence):
        """This version does not live. Everything is as before, and the program says what became of the old one."""
        before = self.state(), self.shown()
        self.starts(0, None)
        self.plan(*plan.split())
        done = self.starts(2, self.put(name, Version(name)))
        self.assertEqual(done.code, 1, done.says)
        self.assertIn(sentence, done.says)
        self.assertEqual((self.state(), self.shown()), before)

    def test_the_old_version_answers_again(self):
        self.install(A)
        self.install(B)
        self.goes_back(C, "500 401", f"{B} answers again")
        self.starts(1, self.good("back"))
        self.assertEqual([(self.at / link).readlink().name for link in ("now", "before")], [A, B])

    def test_the_old_version_is_silent_too(self):
        """Then the note stays, and the next command starts and asks the old one once more before it does anything."""
        self.says("503")
        self.install(A)
        before = self.versions_only()
        self.plan("200", "200", "401")
        done = self.starts(2, self.put(B, Version(B)))
        self.assertEqual((done.code, self.note()), (1, True), done.says)
        self.assertIn(f"{A} has no verified sign of life (the house does not answer); {A} is selected now.", done.says)
        self.assertEqual({path: what for path, what in self.versions_only().items() if B not in path}, before)
        done = self.starts(2, self.put(B, Version(B)))
        self.assertEqual((done.code, self.note()), (0, False), done.says)
        self.assertIn(f"so {A} is selected again.", done.says)

    def test_a_start_that_fails(self):
        self.install(A)
        self.goes_back(C, "fail 401", f"{A} answers again")

    def test_a_late_answer_is_a_sign_of_life(self):
        self.says("500")
        self.speed = 1
        began = time.monotonic()
        self.status = lambda: 401 if time.monotonic() - began >= 5 else 500
        self.install(A)
        self.assertGreaterEqual(time.monotonic() - began, 5)
