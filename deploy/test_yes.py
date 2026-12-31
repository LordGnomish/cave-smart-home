"""The commands offer and yes: what a messenger brings waits, and it runs when the owner says yes to exactly this."""
import fcntl
import json
import os
import sys
import time

from deploy.release_trial import REPO
from deploy.yes_trial import House
from security.run_program import run_program
from security.run_program import running_program

STARTS = ["reset-failed house.service hue-reader.service", "restart house.service hue-reader.service"]
NOT_NEWER = "this version is not newer than one that was here"
NOTHING = "no version waits for a yes"
BUSY = "another command of this program is at work"
# Another program that reads its input out of a pipe with a name, so that it can be made to wait for it.
WAITS = "import os, sys; os.dup2(os.open(sys.argv[1], os.O_RDONLY), 0); os.execv(sys.argv[2], sys.argv[2:])"
# Starts the program and writes down, one after the other, what is brought to the disk and what gets another name.
WRITES_DOWN = """
import os, runpy, sys
says, *sys.argv = sys.argv[1:]
fsync, rename = os.fsync, os.rename
def note(*words):
    with open(says, "a") as out:
        print(*words, file=out)
def fsync_and_note(place):
    fsync(place)
    note("fsync", os.readlink(f"/proc/self/fd/{getattr(place, 'fileno', lambda: place)()}"))
def rename_and_note(old, new, **more):
    rename(old, new, **more)
    note("rename", old, new)
os.fsync, os.rename = fsync_and_note, rename_and_note
runpy.run_path(sys.argv[0], run_name="__main__")
"""


class Begun(House):
    """The version 57 runs, and before it nothing."""

    def setUp(self):
        super().setUp()
        self.trusts()
        self.old = self.waits(57, "one")
        self.good(*self.old.yes)
        self.said()

    def refused(self, words, sentence, given=b""):
        """Nothing changes, and nothing is started."""
        before = self.state()
        done = self.call(*words, given=given)
        self.assertEqual((done.code, sentence in done.says), (1, True), done.says)
        self.assertTrue(done.says.startswith("Refused or interrupted: "), done.says)
        self.assertEqual((self.state(), self.said()), (before, []))


class Yes(Begun):
    def test_the_whole_way(self):
        self.assertEqual((self.now(), self.counter()), (self.old.name, (57, [])))
        made = self.waits(58, "two")
        self.assertEqual((self.now(), self.counter(), self.said()), (self.old.name, (57, []), []))
        self.assertIn(f"Version 58 waits. To take it: yes 58 {made.yes[2]}\n", self.good("shows"))
        self.assertIn(f"{made.name} runs now; {self.old.name} is before it.", self.good(*made.yes))
        self.assertEqual((self.now(), self.counter(), self.note()), (made.name, (58, []), False))
        self.assertEqual(self.said(), STARTS)
        self.assertFalse((self.at / ".waiting").exists())
        self.check_folders()
        says = self.good("shows")
        for line in (f"{made.name} is version 58 of epoch 1.\n", f"{self.old.name} is version 57 of epoch 1.\n",
                     "The greatest number here was 58 of epoch 1.\n"):
            self.assertIn(line, says)
        self.assertNotIn("waits", says)

    def test_a_yes_that_does_not_fit(self):
        self.refused(self.old.yes, NOTHING)
        number, checksum = self.waits(58, "two").yes[1:]
        for words in ((57, checksum), (58, "0" * 64), (58, self.old.yes[2])):
            self.refused(["yes", *words], "the yes is for another version")
        for words in ((58, checksum[:40]), ("058", checksum), ("58x", checksum), (number, checksum.upper())):
            self.refused(["yes", *words], "yes needs the number and the whole checksum of the version that waits")
        for words in (["yes", number], ["offer", number], ["yes", number, checksum, "more"]):
            self.assertEqual(self.call(*words).code, 2)

    def test_everything_is_asked_once_more(self):
        made = self.waits(58, "two")
        for name, sentence in (("programs.tar.gz", "programs.tar.gz is not the one of this version"),
                               ("version.jsonl", "version.json is not signed by owner/programs")):
            path = self.at / ".waiting" / name
            path.write_bytes(b"changed")
            self.refused(made.yes, sentence)
            path.write_bytes(made.files[name])
        self.set_generation(3)
        self.refused(made.yes, "this machine was put back, and the owner has not said from where it goes on")
        self.set_generation(2)
        self.good(*made.yes)

    def test_the_list_is_on_the_disk_before_the_folder_has_its_name(self):
        made, says = self.waits(58, "two"), self.root / "steps"
        python, *words = self.command(*made.yes)
        run_program([python, "-c", WRITES_DOWN, str(says), *words], timeout=60, capture_output=True, check=True,
                    cwd=REPO)
        steps = [step.split() for step in says.read_text().splitlines()]
        named = next(step for step in steps if step[0] == "rename" and step[2] == str(self.at / made.name))
        before = steps[:steps.index(named)]
        self.assertIn(["fsync", f"{named[1]}/.version.json.new"], before)
        self.assertEqual(before[-1], ["fsync", str(self.at)])
        self.assertIn(["fsync", named[1]], before)

    def test_the_way_a_unit_starts_it(self):
        """With -I Python does not look for other files beside the program."""
        made = self.waits(58, "two")
        done = run_program(["/usr/bin/python3", "-I", "-B", *self.command("shows")[1:]], timeout=60, text=True,
                           capture_output=True, cwd=REPO)
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertIn(f"Version 58 waits. To take it: yes 58 {made.yes[2]}\n", done.stdout)

    def test_shows_says_what_cannot_be_read(self):
        self.waits(58, "two")
        counters = [self.last / "counter.json", self.at / "counter.json"]
        for sentence, paths in (("version.json is not right: ", [self.at / ".waiting" / "version.json"]),
                                ("the counter cannot be read in any of its two places.", counters)):
            for path in paths:
                path.write_text("{}")
            says = self.good("shows")
            self.assertIn(f"{self.old.name} is version 57 of epoch 1.\n", says)
            self.assertIn(sentence, says)
            self.assertTrue(says.endswith(".\n"), says)

    def test_one_that_needs_another_machine(self):
        made = self.made(58, "two", {("machine",): {"from": 2, "to": 3}})
        self.brings(self.word(made), "Version 58 is not here yet.")
        self.refused(["offer"], "this version needs another machine", self.parcel(made.files))

    def test_it_goes_back_and_never_comes_again(self):
        made = self.waits(58, "two")
        self.dead = {made.name}
        done = self.call(*made.yes)
        self.assertEqual((done.code, self.now(), self.note()), (1, self.old.name, False), done.says)
        self.assertIn(f"{self.old.name} answers again", done.says)
        self.assertEqual((self.counter(), (self.at / made.name).exists()), ((58, [58]), False))
        self.dead = set()
        self.said()
        for _ in range(3):
            self.brings(self.word(made), "Version 58 is known here.")
            self.refused(["offer"], NOT_NEWER, self.parcel(made.files))
            self.refused(made.yes, NOTHING)
        self.assertIn("The greatest number here was 58 of epoch 1. These went back: 58.\n", self.good("shows"))
        self.good(*self.waits(59, "three").yes)
        self.assertEqual(self.counter(), (59, [58]))

    def test_the_old_one_is_silent_too(self):
        """The note stays. A messenger changes nothing about that, and the next command goes back first."""
        made = self.waits(58, "two")
        self.dead = {made.name, self.old.name}
        done = self.call(*made.yes)
        self.assertEqual((done.code, self.note(), self.counter()), (1, True, (58, [58])), done.says)
        self.said()
        self.brings(self.word(made), "Version 58 is known here.")
        self.assertEqual((self.note(), self.said()), (True, []))
        self.dead = set()
        done = self.call(*made.yes)
        self.assertEqual((done.code, self.now(), self.note()), (1, self.old.name, False), done.says)
        self.assertIn(f"so {self.old.name} is selected again.", done.says)
        self.assertIn(NOTHING, done.says)

    def test_the_owner_knows_that_the_old_one_stays_silent(self):
        made = self.waits(58, "two")
        self.dead = {made.name, self.old.name}
        self.assertEqual(self.call(*made.yes).code, 1)
        newer = self.waits(59, "three")
        self.assertEqual(self.call(*newer.yes).code, 1)
        self.assertIn("goes on all the same", self.good("--although-silent", *newer.yes))
        self.assertEqual((self.now(), self.counter(), self.note()), (newer.name, (59, [58]), False))


class Back(Begun):
    def test_back_and_forward(self):
        made = self.waits(58, "two")
        self.good(*made.yes)
        self.said()
        self.set_generation(3)
        self.refused(["back"], "this machine was put back, and the owner has not said from where it goes on")
        self.set_generation(2)
        self.good("back")
        self.assertEqual((self.now(), self.counter()), (self.old.name, (58, [])))
        self.brings(self.word(made), "Version 58 is known here.")
        self.good("back")
        self.assertEqual((self.now(), self.counter()), (made.name, (58, [])))

    def test_a_version_that_came_with_put(self):
        """It has no list, so it needs no trust.json. The one with a list does."""
        self.there("put")
        self.good("back")
        for name in ("trust.json", "trust.json.sig"):
            (self.last / name).unlink()
        self.good("back")
        self.said()
        self.assertEqual(self.now(), self.chain[0].name)
        self.refused(["back"], "there is no trust.json here yet")


class First(House):
    def test_the_very_first_version(self):
        self.assertIn("there is no trust.json here yet", self.offer(self.word(self.made(57, "one"))).says)
        self.assertNotIn("greatest", self.good("shows"))
        self.trusts()
        self.assertEqual(self.counter(), (56, []))
        made = self.waits(57, "one")
        self.dead = {made.name}
        done = self.call(*made.yes)
        self.assertEqual((done.code, self.now(), self.note()), (1, made.name, False), done.says)
        self.assertIn(f"{made.name} stays selected as the first version", done.says)
        self.assertEqual((self.counter(), (self.at / ".waiting").exists()), ((57, []), False))


class Slow(Begun):
    """A messenger who takes his time. His parcel has arrived but for the last byte."""

    def setUp(self):
        super().setUp()
        self.new, self.later = self.waits(58, "two"), self.made(59, "three")
        self.data = self.parcel(self.word(self.later))
        pipe = self.root / "input"
        os.mkfifo(pipe)
        command = [sys.executable, "-c", WAITS, str(pipe), *self.command("offer")]
        self.messenger = self.enterContext(running_program(command))
        self.pipe = self.enterContext(pipe.open("wb", buffering=0))
        self.pipe.write(self.data[:-1])
        end = time.monotonic() + 20
        while not self.arrives() and time.monotonic() < end:
            time.sleep(0.05)

    def arrives(self):
        return [path.name for path in self.at.glob(".incoming-*/newest.jsonl")]

    def ends(self):
        self.pipe.write(self.data[-1:])
        self.pipe.close()
        return self.messenger.wait(timeout=60)

    def test_nobody_waits_for_him(self):
        self.good("shows")
        self.good(*self.new.yes)
        self.good("back")
        self.good("settle")
        done = self.offer(self.word(self.later))
        self.assertEqual((done.code, "another parcel is just arriving" in done.says), (1, True), done.says)
        self.assertTrue(self.arrives())
        self.assertEqual(self.ends(), 0)
        self.assertFalse(self.arrives())
        self.assertEqual(self.counter(), (58, []))
        self.brings(self.later.files, "Version 59 waits for a yes.")

    def test_he_changes_nothing_while_somebody_is_at_work(self):
        before = {path: what for path, what in self.state().items() if ".incoming-" not in path}
        with (self.at / ".release.lock").open("rb") as lock:
            fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
            done = self.offer(self.word(self.later))
            self.assertIn("another parcel is just arriving", done.says)
            self.assertEqual(self.ends(), 1)
            done = self.offer(self.word(self.later))
            self.assertEqual((done.code, BUSY in done.says), (1, True), done.says)
        self.assertEqual(self.state(), before)

    def test_what_he_leaves_goes_away(self):
        self.messenger.kill()
        self.messenger.wait(timeout=60)
        self.assertTrue(self.arrives())
        self.brings(self.word(self.later), "Version 59 is not here yet.")
        self.assertFalse(self.arrives())
        (self.at / ".incoming-1").mkdir()
        self.there("put")
        self.assertFalse((self.at / ".incoming-1").exists())


class Stopped(Begun):
    """A yes is stopped after each step, or the disk has a fault there. Then the machine starts, and it comes again."""

    def setUp(self):
        super().setUp()
        self.new = self.waits(58, "two")
        self.again = [self.parcel(files) for files in (self.word(self.new), self.new.files)]

    def numbers(self):
        """The number in each of the two places."""
        return {json.loads((folder / "counter.json").read_bytes())["number"] for folder in (self.last, self.at)}

    def each(self, when, dead=()):
        self.dead = set(dead)
        kept, used = self.keep(), 0
        _, steps = self.steps(*self.new.yes)
        for step in range(1, steps + 1):
            with self.subTest(step=step):
                self.back_to(kept)
                self.steps(*self.new.yes, number=step, when=when)
                used += self.look()
        self.assertTrue(5 < used < steps - 5, (used, steps))

    def look(self):
        """Gives back whether the number was used up."""
        used = 58 in self.numbers()
        if self.now() == self.new.name:
            self.assertEqual(self.numbers(), {58})  # It was on both disks before anything was switched.
        ended = self.now() == self.new.name and not self.note()
        if self.note():
            self.assertEqual(json.loads((self.at / ".undo").read_text())["command"], "yes")
        self.good("settle")
        self.assertEqual("Version 58 waits." in self.good("shows"), not used and not self.note())
        self.check_folders()
        self.assertEqual(self.now(), self.new.name if ended else self.old.name)
        for parcel in self.again:
            self.call("offer", given=parcel)
        done = self.call(*self.new.yes)
        self.assertEqual(done.code, 1 if used or self.dead else 0, done.says)
        runs = ended or not used and not self.dead
        self.assertEqual(self.now(), self.new.name if runs else self.old.name)
        self.assertEqual((self.numbers(), self.note()), ({58}, False))
        self.assertNotIn("waits", self.good("shows"))
        return used

    def test_one_that_is_well(self):
        self.each("after")

    def test_one_that_is_not_well(self):
        self.each("after", [self.new.name])

    def test_the_disk_has_a_fault(self):
        self.each("fails")
