"""Every command writes down at its end what it leaves, and only then its note goes away. So left.look finds what
another hand has changed, and never what a command has done itself."""
import os
import shutil

from deploy import left
from deploy import release_trial
from deploy import yes_trial


class List(release_trial.Line):
    def looks(self, *sentences):
        """What is not as the last command has left it."""
        self.assertEqual(list(left.look(self.last, self.at)), list(sentences))

    def fits(self, now, before, *others):
        """These versions are here and no note, and the list says nothing else."""
        link = self.at / "before"
        self.assertEqual(self.now(), now)
        self.assertEqual(os.readlink(link) if link.is_symlink() else None, before)
        there = {name for name in os.listdir(self.at) if release_trial.COMMIT.fullmatch(name)}
        self.assertEqual(there, {now, before, *others} - {None})
        self.assertFalse(self.note())
        self.looks()

    def file(self):
        """After each writing it is another one, also when the same stands in it."""
        found = os.stat(self.last / "left.json")
        return found.st_ino, found.st_mtime_ns, found.st_ctime_ns

    def does_not_touch_it(self, code, *words):
        before = self.file()
        done = self.call(*words)
        self.assertEqual((done.code, self.file()), (code, before), done.says)


class WhatIsLeft(List):
    def test_each_command(self):
        one = self.version("one")
        self.good(*self.put_words(one))
        self.fits(one.name, None)
        two = self.version("two")
        self.good(*self.put_words(two))
        self.fits(two.name, one.name)
        self.good("back")
        self.fits(one.name, two.name)
        self.good(*self.put_words(two))
        self.fits(two.name, one.name)

    def test_versions_go_away(self):
        self.there("one", "two", "three", "four", "five")
        names = [made.name for made in self.chain]
        self.fits(names[4], names[3], names[2])

    def test_not_well(self):
        self.there("one", "two")
        one, two = (made.name for made in self.chain)
        three = self.version("three")
        self.dead = {three.name}
        self.assertEqual(self.call(*self.put_words(three)).code, 1)
        self.fits(two, one)
        self.dead = {one}
        self.assertEqual(self.call("back").code, 1)
        self.fits(two, one)

    def test_first_not_well(self):
        one = self.version("one")
        self.dead = {one.name}
        self.assertEqual(self.call(*self.put_words(one)).code, 1)
        self.fits(one.name, None)

    def test_nothing_touches_the_file(self):
        self.there("one", "two")
        put = self.put_words(self.version("three"))
        for code, *words in (
            (1, *put[:-1], "0" * 64), (1, "yes", 1, "0" * 64), (1, "offer"), (0, "shows"), (0, "settle"),
            (2, "take"), (2, "last-was", self.chain[0].name),
        ):
            with self.subTest(command=words[0]):
                self.does_not_touch_it(code, *words)

    def test_nobody_saw_the_end(self):
        self.there("one", "two")
        one, two = (made.name for made in self.chain)
        three = self.version("three")
        self.dead = {two, three.name}
        self.does_not_touch_it(1, *self.put_words(three))
        self.does_not_touch_it(1, "back")
        self.does_not_touch_it(1, "--although-silent", "yes", 1, "0" * 64)
        self.assertTrue(self.note())
        self.dead = set()
        self.assertEqual(self.refused_yes().code, 1)
        self.fits(two, one)

    def test_a_change_by_hand_stays(self):
        self.there("one", "two")
        one, two = self.chain
        (self.at / one.name / "house").chmod(0o775)
        sentence = f"{one.name}: house has other rights"
        self.looks(sentence)
        for words in (["back"], self.put_words(two), self.put_words(one)):
            with self.subTest(command=words[:2]):
                self.good(*words)
                self.looks(sentence)

    def test_brought_once_more(self):
        """Neither the version that runs nor the one before it, because without these two no command begins."""
        self.there("one", "two", "three")
        one, two, three = self.chain
        shutil.rmtree(self.at / one.name)
        self.looks(f"{one.name} is gone")
        other = release_trial.Version("another one")
        one.programs, one.panel = other.programs, other.panel
        self.good(*self.put_words(one))
        self.fits(one.name, three.name, two.name)


class Stopped(List):
    def test_stop_at_the_end(self):
        """When the note is gone the list is there, and when the note is there the next command puts both right."""
        self.there("one", "two")
        one, two = (made.name for made in self.chain)
        three = self.version("three")
        words, kept = self.put_words(three), self.keep()
        _, total = self.steps(*words)
        ends = {True: 0, False: 0}
        for number in range(total - 11, total + 1):
            for when in ("before", "after"):
                with self.subTest(number=number, when=when):
                    self.back_to(kept)
                    self.assertEqual(self.steps(*words, number=number, when=when), (-9, None))
                    has_note = self.note()
                    ends[has_note] += 1
                    if has_note:
                        self.assertEqual(self.refused_yes().code, 1)
                        self.fits(two, one)
                    else:
                        self.fits(three.name, two, one)
        self.assertTrue(ends[True] and ends[False], ends)

    def test_stop_on_the_way_back(self):
        self.stopped_put()
        one, two, _ = (made.name for made in self.chain)
        kept = self.keep()
        for number in range(1, self.refused_yes().steps + 1):
            with self.subTest(number=number):
                self.back_to(kept)
                self.assertEqual(self.steps("yes", 1, "0" * 64, number=number, when="after"), (-9, None))
                self.assertEqual(self.refused_yes().code, 1)
                self.fits(two, one)

    def test_settle_after_a_stopped_put(self):
        self.stopped_put()
        one, two, _ = (made.name for made in self.chain)
        self.does_not_touch_it(0, "settle")
        self.assertTrue(self.note())
        self.good("back")
        self.fits(one, two)


class DiskWithAFault(List):
    def test_disk_cannot_write(self):
        """No version goes back for it, and everybody hears of it."""
        self.there("one", "two")
        one, two = (made.name for made in self.chain)
        three = self.version("three")
        path = self.last / "left.json"
        path.unlink()
        (path / "something").mkdir(parents=True)
        says = self.good(*self.put_words(three))
        self.assertEqual((self.now(), self.note()), (three.name, False))
        self.assertRegex(says, r"(?m)^What this command leaves cannot be written down \(.+\), and look will say so\.$")
        self.looks("there is no list of what the last command has left")
        shutil.rmtree(path)
        self.good("back")
        self.fits(two, three.name, one)


class WithAYes(List, yes_trial.House):
    def test_yes(self):
        self.trusts()
        one = self.waits(57, "one")
        self.assertFalse((self.last / "left.json").exists())
        self.good(*one.yes)
        self.fits(one.name, None)
        before = self.file()
        two = self.waits(58, "two")
        self.assertEqual(self.file(), before)
        self.good(*two.yes)
        self.fits(two.name, one.name)
        path = self.at / two.name / "version.json"
        right = path.read_bytes()
        path.write_bytes(right + b"x")
        self.looks(f"{two.name}: version.json has other content")
        path.write_bytes(right)
        three = self.waits(59, "three")
        self.dead = {three.name}
        self.assertEqual(self.call(*three.yes).code, 1)
        self.fits(two.name, one.name)
