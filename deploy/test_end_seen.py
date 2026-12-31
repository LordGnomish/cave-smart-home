"""A command of the release program takes its note away only when it has seen how it ends."""
import fcntl
import json
import os
import shutil
import threading
import time

from deploy.release_trial import Line


class EndSeen(Line):
    """The ten ends that the release program has to see before it finishes."""

    def before_name(self):
        link = self.at / "before"
        return link.readlink().name if link.is_symlink() else None

    def set_links(self, now, before):
        for name, target in (("now", now), ("before", before)):
            link = self.at / name
            link.unlink(missing_ok=True)
            if target is not None:
                os.symlink(target, link)

    def write_note(self, note):
        (self.at / ".undo").write_text(json.dumps(note))

    def read_note(self):
        return json.loads((self.at / ".undo").read_text())

    def failed_put(self):
        self.there("one", "two")
        old, made = self.now(), self.version("three")
        self.dead.update((old, made.name))
        done = self.call(*self.put_words(made))
        self.assertEqual(done.code, 1, done.says)
        self.assertIn(f"No sign of life from {made.name}", done.says)
        self.assertIn(f"{old} has no verified sign of life", done.says)
        self.assertIn("The note stays", done.says)
        self.assertEqual(self.now(), old)
        self.assertTrue(self.note())
        return old, made

    def last_was(self):
        """The one command that starts nothing itself. So it shows best what the way back before it has done."""
        return self.call("last-was", self.chain[0].name, given=b"yes\n")

    def ends_well(self, done):
        self.assertEqual((done.code, self.note()), (0, False), done.says)

    def refuses_while(self, old):
        before = self.state()
        put_words = self.put_words(self.version("next"))
        take_given = self.take_input(self.version("taken-next"))
        runs = [(put_words, b""), (["back"], b""), (["take"], take_given), (["last-was", old], b"yes\n")]
        for words, given in runs:
            done = self.call(*words, given=given)
            self.assertEqual(done.code, 1, done.says)
            self.assertIn(f"a good end, {old} is selected again, and it gives no sign of life", done.says)
            self.assertEqual(self.state(), before)

    def test_put_new_and_old_silent(self):
        old, _ = self.failed_put()
        self.refuses_while(old)
        self.dead.discard(old)
        self.ends_well(self.last_was())

    def test_back_target_and_old_silent(self):
        self.there("one", "two", "three")
        target, old = self.before_name(), self.now()
        self.dead.update((target, old))
        done = self.call("back")
        self.assertEqual(done.code, 1, done.says)
        self.assertIn(f"{target} showed no sign of life", done.says)
        self.assertIn(f"{old} is selected and has no verified sign of life", done.says)
        self.assertEqual(self.now(), old)
        self.assertTrue(self.note())
        self.refuses_while(old)
        self.dead.discard(old)
        self.ends_well(self.last_was())

    def test_although_silent(self):
        old, _ = self.failed_put()
        silent, alive = self.version("silent"), self.version("alive")
        self.dead.add(silent.name)
        done = self.call(*self.put_words(self.version("plain")))
        self.assertEqual(done.code, 1, done.says)
        self.assertNotIn("goes on all the same", done.says)
        self.assertTrue(self.note())
        done = self.call("--although-silent", *self.put_words(silent))
        self.assertEqual(done.code, 1, done.says)
        self.assertEqual(self.now(), old)
        self.assertTrue(self.note())
        wrong = self.put_words(self.version("wrong"))
        wrong[-1] = "0" * 64
        done = self.call("--although-silent", *wrong)
        self.assertEqual(done.code, 1, done.says)
        self.assertEqual(self.now(), old)
        self.assertTrue(self.note())
        done = self.call("--although-silent", *self.put_words(alive))
        self.assertEqual(done.code, 0, done.says)
        self.assertIn(f"{old} gives no sign of life", done.says)
        self.assertIn("and the command goes on all the same", done.says)
        self.assertEqual(self.now(), alive.name)
        self.assertFalse(self.note())

    def test_first_version_silent(self):
        made = self.version("first")
        self.dead.add(made.name)
        self.plan("0", "ignored")
        done = self.call(*self.put_words(made))
        self.assertEqual(done.code, 1, done.says)
        self.assertEqual(self.now(), made.name)
        self.assertTrue(self.note())
        self.assertIn("Its programs cannot be stopped.", done.says)
        self.assertIn(f"the next command takes {made.name} away again", done.says)
        self.plan("ignored")
        before = self.state()
        done = self.last_was()
        self.assertEqual(done.code, 1, done.says)
        self.assertIn("the last command did not come to a good end, and its programs cannot be stopped", done.says)
        self.assertEqual(self.state(), before)
        self.plan()
        self.ends_well(self.last_was())
        self.assertIsNone(self.now())
        self.assertFalse(self.note())
        self.assertEqual(self.runs(), {})
        second = self.version("second")
        self.dead.add(second.name)
        done = self.call(*self.put_words(second))
        self.assertEqual(done.code, 1, done.says)
        self.assertEqual(self.now(), second.name)
        self.assertFalse(self.note())
        self.assertEqual(self.runs(), {})

    def test_reader_matters_only_if_it_ran(self):
        self.there("one", "two")
        made = self.version("three")
        self.plan("reader-dies", "0", "0")
        done = self.call(*self.put_words(made))
        self.assertEqual(done.code, 1, done.says)
        self.assertIn("hue-reader.service does not run any more", done.says)
        self.assertEqual(self.now(), self.chain[1].name)
        self.assertFalse(self.note())
        (self.root / "units" / "hue-reader.service").unlink()
        made2 = self.version("four")
        self.plan("0", "0")
        self.good(*self.put_words(made2))
        self.assertEqual(self.now(), made2.name)
        self.assertFalse(self.note())

    def test_start_ignored_runs_another_version(self):
        self.there("one", "two")
        made = self.version("three")
        self.plan("ignored", "0", "0")
        done = self.call(*self.put_words(made))
        self.assertEqual(done.code, 1, done.says)
        self.assertIn("house.service runs another version", done.says)
        self.assertEqual(self.now(), self.chain[1].name)
        self.assertFalse(self.note())

    def test_notes_that_do_not_fit(self):
        self.stopped_put()
        kept, note = self.keep(), self.read_note()
        old, older, new = note["now"], note["before"], note["to"]
        gone, file, link = "f" * 40, "a" * 40, "b" * 40
        (self.root / "good").write_text(json.dumps(note))
        table = [
            # What is wrong, what changes in the note, and where now and before lead.
            ("a field more", {"more": 1}, new, old),
            ("another command", {"command": "shows"}, new, old),
            ("a number", {"made": 1}, new, old),
            ("a version that is not here", {"now": gone}, new, gone),
            ("before without now", {"now": None}, None, older),
            ("both are the same", {"before": old}, new, old),
            ("it was selected before", {"to": old}, old, older),
            ("it was selected before that", {"to": older}, old, older),
            ("a file and no folder", {"to": file}, old, older),
            ("not made and not here", {"made": False, "to": gone}, old, older),
            ("back to another one", {"command": "back", "made": False}, old, older),
            ("now leads to a third one", {}, older, older),
            ("before leads to a third one", {}, new, new),
            ("before leads somewhere and was nowhere", {"now": None, "before": None}, new, older),
            ("now leads to a folder that is gone", {"to": gone}, gone, old),
            ("a version that is a link", {"now": link}, link, older),
            ("a take that is written down and not selected", {"command": "take"}, old, older),
        ]
        put_words = self.put_words(self.version("more"))
        given = self.take_input(self.version("and more"))
        last = (["last-was", old], b"yes\n")
        commands = [(["settle"], b""), (put_words, b""), (["back"], b""), (["take"], given), last]
        table += [("no file", None, new, old), ("a link", "link", new, old), ("no text", "{", new, old),
                  ("a field is missing", "less", new, old)]
        for what, changes, now, before in table:
            with self.subTest(what=what):
                self.back_to(kept)
                (self.at / file).write_text("x")
                (self.at / link).symlink_to(old)
                (self.last / "taken").write_text(f"{new}\n")
                self.set_links(now, before)
                path = self.at / ".undo"
                if isinstance(changes, dict):
                    self.write_note(note | changes)
                elif changes == "less":
                    self.write_note({name: value for name, value in note.items() if name != "made"})
                elif changes == "{":
                    path.write_text("{")
                else:
                    path.unlink()
                    path.symlink_to(self.root / "good") if changes else path.mkdir()
                (self.at / ".staging-1").mkdir()
                (self.at / ".switch-2").write_text("s")
                (self.at / ".incoming-3").write_text("i")
                right = self.state()
                for words, stdin in commands:
                    done = self.call(*words, given=stdin)
                    self.assertEqual(done.code, 1, done.says)
                    self.assertIn(".undo does not fit what lies here", done.says)
                    self.assertEqual(self.state(), right)

    def test_notes_that_fit(self):
        self.stopped_put()
        snap = self.keep()
        note = self.read_note()
        A, B, C = note["now"], note["before"], note["to"]
        first = {**note, "now": None, "before": None}
        cases = [
            (note, C, B, True), (note, C, A, True), (note, A, B, True), (note, A, B, False),
            (note, A, A, True), (note, A, A, False), (first, None, None, True), (first, None, None, False),
            (first, C, None, True),
        ]
        for one, now_link, before_link, keep in cases:
            self.back_to(snap)
            self.write_note(one)
            self.set_links(now_link, before_link)
            if not keep:
                shutil.rmtree(self.at / C)
            done = self.call("settle")
            self.assertEqual(done.code, 0, done.says)
            self.assertEqual(self.now(), one["now"])
            self.assertEqual(self.before_name(), one["before"])

    def test_settle_waits(self):
        self.there("one", "two")
        before = self.state()
        lock = open(self.at / ".release.lock", "a+")
        fcntl.flock(lock, fcntl.LOCK_EX)
        start = open(self.at / ".release.start", "a+")
        fcntl.flock(start, fcntl.LOCK_EX)
        done = self.call("settle")
        self.assertEqual(done.code, 0, done.says)
        self.assertEqual(done.says, "")
        self.assertEqual(self.state(), before)
        fcntl.flock(start, fcntl.LOCK_UN)
        start.close()
        self.speed = 1000
        done = self.call("settle", timeout=60)
        self.assertEqual(done.code, 1, done.says)
        self.assertIn("another command of this program has been at work for 15 minutes", done.says)
        self.assertEqual(self.state(), before)
        fcntl.flock(lock, fcntl.LOCK_UN)
        lock.close()
        self.stopped_put()
        expected = self.read_note()["now"]
        lock = open(self.at / ".release.lock", "a+")
        fcntl.flock(lock, fcntl.LOCK_EX)
        self.speed = 1
        out = {}

        def go():
            out["done"] = self.call("settle", timeout=30)

        thread = threading.Thread(target=go)
        thread.start()
        time.sleep(0.5)
        fcntl.flock(lock, fcntl.LOCK_UN)
        lock.close()
        thread.join(30)
        self.assertEqual(out["done"].code, 0, out["done"].says)
        self.assertEqual((self.now(), self.note()), (expected, True))

    def test_stopped_put_not_done_even_if_taken_last(self):
        self.there("one", "two", taken=True)
        older, newer = self.chain[0], self.chain[1]
        self.assertEqual(self.taken()[-1], newer.name)
        self.good("back")
        self.assertEqual(self.now(), older.name)
        kept = self.keep()
        words = self.put_words(newer)
        step = 0
        while self.now() != newer.name:
            step += 1
            self.back_to(kept)
            self.assertEqual(self.steps(*words, number=step, when="after"), (-9, None))
        self.good("settle")
        self.assertEqual((self.now(), self.note()), (older.name, True))
