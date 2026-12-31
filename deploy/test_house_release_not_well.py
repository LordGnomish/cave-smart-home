"""What house_release.py does with a version that is not well, and how often it starts and asks for that."""
import sys
import time

from deploy.release_trial import ENDPOINT
from deploy.release_trial import Trial
from deploy.release_trial import Version

A, B, C = "a" * 40, "b" * 40, "c" * 40
# It writes down its words. At each `restart` the next word of the plan says what the house answers from then on.
SYSTEMCTL = f"""#!{sys.executable}
import pathlib
import sys
here = pathlib.Path(__file__).parent
with (here / "calls").open("a") as calls:
    calls.write(" ".join(sys.argv[1:]) + "\\n")
plan = (here / "plan").read_text().split()
if sys.argv[1] == "restart" and plan:
    (here / "plan").write_text(" ".join(plan[1:]))
    if plan[0] == "fail":
        sys.exit(1)
    (here / "answer").write_text(plan[0])
"""


class NotWell(Trial):
    def setUp(self):
        super().setUp()
        self.systemctl = self.root / "systemctl"
        self.systemctl.write_text(SYSTEMCTL)
        self.systemctl.chmod(0o755)
        self.plan("")
        self.says("401")

    def plan(self, words):
        (self.root / "plan").write_text(words)

    def says(self, status):
        (self.root / "answer").write_text(status)

    def status(self):
        return int((self.root / "answer").read_text())

    def starts(self, times, done):
        """This often both programs were started anew since the last look, and only then was the house asked."""
        path = self.root / "calls"
        said = path.read_text().splitlines() if path.exists() else []
        path.unlink(missing_ok=True)
        both = [f"{word} house.service hue-reader.service" for word in ("reset-failed", "restart")]
        self.assertEqual(said, both * times)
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
        self.plan(plan)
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
        self.says("503")
        self.install(A)
        self.goes_back(B, "200", f"{A} has no verified sign of life")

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
