"""What a version that was started has to show, and when a service that was stopped is quiet."""
import json
import os
import shutil
import stat
import types
from unittest import mock

from deploy.house_release import Problem
from deploy.house_release import read_settings
from deploy.release_trial import COMMIT
from deploy.release_trial import SYSTEMCTL
from deploy.release_trial import Line
from deploy.release_trial import pack

HOUSE = "house.service"
READER = "hue-reader.service"
SILENT = "a good end, {} is selected again, and it gives no sign of life ({})"


class Needed(Line):
    """The reader, the last answer of the house, quiet stops, and --although-silent."""

    def next_command(self):
        """The one command that starts nothing itself. So it shows best what the way back before it has done."""
        return self.call("last-was", self.chain[0].name, given=b"yes\n")

    def folders(self):
        return sorted(path.name for path in self.at.iterdir() if COMMIT.fullmatch(path.name))

    def ends(self, done, code, note):
        self.assertEqual((done.code, self.note()), (code, note), done.says)

    def refuses_until_the_reader_runs(self, old):
        """A new process finds the note. While the reader dies under the version of before, nothing goes on."""
        there, taken = self.folders(), self.taken()
        self.plan("reader-dies")
        done = self.next_command()
        self.ends(done, 1, True)
        self.assertIn(SILENT.format(old, f"{READER} does not run"), done.says)
        self.assertEqual((self.now(), self.folders(), self.taken()), (old, there, taken))
        self.ends(self.next_command(), 0, False)
        self.assertEqual(self.now(), old)

    def test_a_house_without_a_reader(self):
        """The reader runs until the owner takes it out of the settings. From then on it is stopped."""
        self.there("one", "two")
        self.assertEqual(self.runs(), dict.fromkeys(("house", "hue-reader"), self.now()))
        for users in ((), (7,)):
            with self.subTest(users=users):
                self.set_up(*users)
                self.good("back")
                self.assertEqual(self.runs(), {"house": self.now()})

    def test_settings_that_cannot_be_read(self):
        self.there("one", "two")
        words = self.put_words(self.version("three"))
        self.said()
        path, right = self.root / "settings.json", {"user": 491, "things": ["lamp-1"]}
        wrong = ["{", "[]", '{"port": 1, "port": 1}']
        lists = [None, 7, [], [7], [{}], [right, right], [{"user": user, "things": []} for user in range(17)]]
        parts = ({"user": "491"}, {"user": True}, {"more": 1}, {"things": "lamp-1"}, {"things": [1]})
        wrong += [json.dumps({"readers": readers}) for readers in lists + [[right | part] for part in parts]]
        (self.at / ".staging-1").mkdir()
        before = self.state()
        for text in wrong:
            with self.subTest(text=text):
                path.write_text(text)
                done = self.call(*words)
                self.ends(done, 1, False)
                self.assertIn("the settings of the house are not right", done.says)
                self.assertEqual((self.state(), self.said()), (before, []))
                self.assertEqual(self.call("wanted", READER).code, 255)

    def test_settings_that_somebody_else_can_change(self):
        self.there("one")
        path, other = self.root / "settings.json", self.root / "other.json"
        self.good("wanted", READER)
        for what, does in (("others may write", lambda: path.chmod(0o646)), ("gone", path.unlink),
                           ("a group may write", lambda: path.chmod(0o660)),
                           ("a pipe", lambda: (path.unlink(), os.mkfifo(path, 0o600))),
                           ("another owner", lambda: os.chown(path, 65534, 0)),
                           ("a link", lambda: (path.rename(other), path.symlink_to(other)))):
            with self.subTest(what=what):
                self.set_up(491)
                does()
                self.assertEqual(self.call("wanted", READER).code, 255)
                path.unlink(missing_ok=True)

    def test_only_an_ordinary_file_is_read(self):
        """What the kernel says about the open file counts. Here it is played, and the text would be right."""
        path = self.root / "settings.json"
        self.assertEqual(read_settings(path)[0], (HOUSE, READER))
        for kind in (stat.S_IFIFO, stat.S_IFDIR, stat.S_IFCHR, stat.S_IFBLK, stat.S_IFSOCK, stat.S_IFLNK):
            other = types.SimpleNamespace(st_mode=kind | 0o600, st_uid=0)
            with self.subTest(kind=oct(kind)), mock.patch("os.fstat", return_value=other):
                self.assertRaises(Problem, read_settings, path)

    def test_what_a_unit_asks(self):
        """The condition of the reader's own unit, at every start and also at the one of the machine."""
        for users, reader in (((), 1), ((7,), 1), ((491,), 0), ((7, 491), 0)):
            with self.subTest(users=users):
                self.set_up(*users)
                self.assertEqual([self.call("wanted", unit).code for unit in (HOUSE, READER)], [0, reader])
                self.assertEqual(list(self.at.iterdir()), [])

    def test_the_settings_change_during_the_command(self):
        """Nobody knows then what was looked at, also not when it has gone back. So the note stays."""
        self.there("one", "two")
        words, kept, change = self.put_words(self.version("three")), self.keep(), "the settings have changed while"
        self.status = lambda: (self.set_up(), 401)[1]
        self.plan("reader-dies")
        done = self.call(*words)
        self.ends(done, 1, True)
        self.assertIn(change, done.says)
        self.back_to(kept)
        self.set_up(491)
        done = self.call(*words)
        self.ends(done, 1, True)
        self.assertIn(change, done.says)
        self.ends(self.next_command(), 0, False)
        self.assertEqual((self.now(), self.runs()), (self.chain[1].name, {"house": self.chain[1].name}))

    def test_the_settings_change_during_take(self):
        """Then it is not written down either, so the next command goes back."""
        self.there("one", "two", taken=True)
        given, before = self.take_input(self.version("three")), self.taken()
        self.status = lambda: (self.set_up(), 401)[1]
        self.ends(self.call("take", given=given), 1, True)
        self.assertEqual(self.taken(), before)
        self.ends(self.next_command(), 0, False)
        self.assertEqual(self.now(), self.chain[1].name)

    def test_the_settings_change_after_take_has_written_it_down(self):
        """From that moment on the version counts as taken, and a later change has nothing to do with it."""
        self.there("one", "two", taken=True)
        kept, made, step = self.keep(), self.version("three"), 0
        given = self.take_input(made)
        while made.name not in self.taken():
            step += 1
            self.back_to(kept)
            self.steps("take", given=given, number=step, when="after")
        self.assertTrue(self.note())
        self.set_up()
        self.said()
        self.ends(self.next_command(), 0, False)
        self.assertEqual((self.now(), self.said()), (made.name, []))

    def test_any_change_of_the_settings_counts(self):
        """Also one that says nothing about the services."""
        self.there("one", "two")
        path = self.root / "settings.json"
        text = path.read_text()
        self.status = lambda: (path.write_text(text + " "), 401)[1]
        self.ends(self.call(*self.put_words(self.version("three"))), 1, True)
        self.ends(self.next_command(), 0, False)

    def test_the_settings_change_during_the_way_back(self):
        self.stopped_put()
        self.status = lambda: (self.set_up(), 401)[1]
        self.ends(self.next_command(), 1, True)
        self.ends(self.next_command(), 0, False)

    def test_a_reader_that_nobody_wants_has_to_be_over(self):
        self.there("one", "two")
        self.set_up()
        kept, words = self.keep(), self.put_words(self.version("three"))
        no = f"({READER} is not wanted, and something of it still runs)"
        self.plan("ignored")
        done = self.call(*words)
        self.ends(done, 1, False)
        self.assertIn(no, done.says)
        self.back_to(kept)
        self.left(READER, "inactive", 0, "", 1)
        done = self.call(*words)
        self.ends(done, 1, True)
        self.assertEqual(done.says.count(no), 2)

    def test_the_owner_takes_the_reader_out_after_a_kill(self):
        """The note of before knows nothing about it. What the settings say at that moment counts."""
        self.stopped_put()
        self.set_up()
        self.ends(self.next_command(), 0, False)
        self.assertEqual(self.runs(), {"house": self.chain[1].name})

    def test_reader_broken_before_command(self):
        self.there("one", "two")
        (self.root / "units" / READER).unlink()
        third, fourth = self.version("three"), self.version("four")
        self.good(*self.put_words(third))
        (self.root / "units" / READER).unlink()
        self.plan("reader-dies")
        done = self.call(*self.put_words(fourth))
        self.ends(done, 1, False)
        self.assertIn(f"({READER} does not run); {third.name} answers again", done.says)
        self.assertEqual(self.now(), third.name)

    def test_reader_dies_under_both_put(self):
        self.there("one", "two")
        old = self.now()
        self.plan("reader-dies", "reader-dies")
        done = self.call(*self.put_words(self.version("three")))
        self.ends(done, 1, True)
        self.assertEqual(done.says.count(f"({READER} does not run)"), 2)
        self.refuses_until_the_reader_runs(old)

    def test_reader_dies_under_both_back(self):
        self.there("one", "two")
        old = self.now()
        self.plan("reader-dies", "reader-dies")
        done = self.call("back")
        self.ends(done, 1, True)
        self.assertEqual(done.says.count(f"({READER} does not run)"), 2)
        self.refuses_until_the_reader_runs(old)

    def test_after_kill(self):
        self.stopped_put()
        self.refuses_until_the_reader_runs(self.chain[1].name)

    def test_after_kill_and_settle(self):
        self.stopped_put()
        self.good("settle")
        self.assertTrue(self.note())
        self.refuses_until_the_reader_runs(self.chain[1].name)

    def says(self, *answers):
        """The next answers of the house. After them it says 401 again."""
        left = list(answers)
        self.status = lambda: left.pop(0) if left else 401

    def test_last_answer(self):
        self.there("one", "two")
        old, kept = self.now(), self.keep()
        no = "(the house does not answer any more)"
        for answers, code, note, count in (
                ((401, 500, 401, 500), 1, True, 2), ((401, 500, 401, 401), 1, False, 1),
                ((500, 500, 401, 503), 0, False, 0), ((503, 401), 0, False, 0)):
            with self.subTest(answers=answers):
                self.back_to(kept)
                self.says(*answers)
                done = self.call(*self.put_words(self.version(f"new {answers}")))
                self.ends(done, code, note)
                self.assertEqual(done.says.count(no), count)
                self.assertEqual(self.now(), old if code else self.chain[-1].name)

    def leads(self, unit, where):
        """The main process of this unit is another program from now on."""
        program = self.root / "proc" / (self.root / "units" / unit).read_text().strip() / "exe"
        program.unlink()
        program.symlink_to(where)

    def test_programs_from_another_place(self):
        self.there("one", "two")
        for unit, name in ((HOUSE, "house"), (READER, "hue-reader")):
            for place in (f"elsewhere/{{}}/{name}", "at/{}/another"):
                with self.subTest(unit=unit, place=place):
                    made = self.version(f"{unit} {place}")
                    self.leads(HOUSE, self.at / made.name / "house")
                    self.leads(READER, self.at / made.name / "hue-reader")
                    self.leads(unit, self.root / place.format(made.name))
                    self.plan("ignored")
                    done = self.call(*self.put_words(made))
                    self.ends(done, 1, False)
                    self.assertIn(f"({unit} runs another version)", done.says)

    def test_start_fails(self):
        self.there("one", "two")
        self.plan("fail")
        done = self.call(*self.put_words(self.version("three")))
        self.ends(done, 1, False)
        self.assertIn("(the programs cannot be started)", done.says)

    def test_a_service_that_is_not_active_does_not_run(self):
        """It has a main process, but systemd says that it is on its way up or down."""
        self.there("one", "two")
        script = SYSTEMCTL.replace("state=active control=0", "state=deactivating control=0")
        self.assertNotEqual(script, SYSTEMCTL)
        self.systemctl.write_text(script)
        done = self.call(*self.put_words(self.version("three")))
        self.ends(done, 1, True)
        self.assertEqual(done.says.count(f"({HOUSE} does not run)"), 2)

    def test_three_seconds_lie_between_two_looks(self):
        """The one test in which the clock of the program does not run faster."""
        self.speed = 1
        self.there("one")
        first, second = map(float, (self.root / "looks").read_text().split())
        self.assertGreater(second - first, 2.9)

    def test_house_does_not_run(self):
        """Somebody answers at its port, but the service has no process."""
        self.there("one", "two")
        (self.root / "units" / HOUSE).unlink()
        self.plan("ignored")
        done = self.call(*self.put_words(self.version("three")))
        self.ends(done, 1, False)
        self.assertIn(f"({HOUSE} does not run)", done.says)

    def test_stopped_means_quiet(self):
        kept = self.keep()
        noisy = [("inactive", 0, "", 1), ("failed", 0, "/system.slice/x", 1), ("inactive", 7, "", None),
                 ("activating", 0, "", None), ("deactivating", 0, "", None)]
        quiet = [("inactive", 0, "", None), ("failed", 0, "", None), ("inactive", 0, "/system.slice/x", 0)]
        for unit in (HOUSE, READER):
            for words in (*noisy, *quiet):
                with self.subTest(unit=unit, words=words):
                    self.back_to(kept)
                    made = self.version(f"{unit} {words}")
                    self.dead.add(made.name)
                    self.left(unit, *words)
                    done = self.call(*self.put_words(made))
                    self.ends(done, 1, words in noisy)
                    self.assertEqual("Its programs cannot be stopped." in done.says, words in noisy)
                    before, done = self.state(), self.next_command()
                    self.assertEqual(done.code, 1 if words in noisy else 0, done.says)
                    if words in noisy:
                        self.assertIn("and its programs cannot be stopped", done.says)
                        self.assertEqual(self.state(), before)
                    self.left(unit)

    def test_the_kernel_shows_nothing(self):
        """No groups of processes at all, or one that cannot be read. That is not the same as a group that is gone."""
        kept, groups = self.keep(), self.root / "groups"
        group = groups / "system.slice" / READER
        for said in (None, "", "frozen 0\n", "populated\n", "populated 2\n", "populated 00\n", "a folder", "no groups"):
            with self.subTest(said=said):
                self.back_to(kept)
                shutil.rmtree(group, ignore_errors=True)
                group.mkdir(parents=True)
                if said == "a folder":
                    (group / "cgroup.events").mkdir()
                elif said == "no groups":
                    shutil.rmtree(group)
                    (groups / "cgroup.controllers").unlink()
                elif said is not None:
                    (group / "cgroup.events").write_text(said)
                made = self.version(f"new {said}")
                self.dead.add(made.name)
                done = self.call(*self.put_words(made))
                self.ends(done, 1, True)
                self.assertIn("systemctl does not say what runs", done.says)

    def test_flag_only_where_a_version_is_selected(self):
        self.there("one", "two", taken=True)
        three = self.version("three")
        self.dead.update((self.chain[1].name, three.name))
        self.ends(self.call(*self.put_words(three)), 1, True)
        before = self.state()
        for words in (["last-was", self.chain[0].name], ["shows"], ["settle"]):
            with self.subTest(words=words):
                done = self.call("--although-silent", *words, given=b"yes\n")
                self.ends(done, 2, True)
                self.assertIn("--although-silent goes only with put, take, yes and back", done.says)
                self.assertEqual(self.state(), before)
        kept, four = self.keep(), self.version("four")
        sent = pack(four.parts(four.content, three.content, self.chain[1].content).items())
        for words, given, name in ((["back"], b"", self.chain[0].name), (["take"], sent, four.name)):
            with self.subTest(words=words):
                self.back_to(kept)
                done = self.call("--although-silent", *words, given=given)
                self.ends(done, 0, False)
                self.assertIn("goes on all the same", done.says)
                self.assertEqual(self.now(), name)

    def test_look_fails(self):
        self.there("one", "two")
        kept = self.keep()
        said = {"MainPID": "7", "ControlPID": "0", "ActiveState": "active", "ControlGroup": ""}
        table = [{name: value for name, value in said.items() if name != gone} for gone in said]
        table += [said | {name: "many"} for name in ("MainPID", "ControlPID")]
        for found in table:
            with self.subTest(found=found):
                self.back_to(kept)
                block = "".join(f"{name}={value}\\n" for name, value in found.items())
                show = "".join(f"Id={unit}\\n{block}\\n" for unit in (HOUSE, READER))
                show = f"[ \"$does\" = show ] && printf '{show}' && exit 0\n"
                self.systemctl.write_text(SYSTEMCTL.replace("does=$1\n", f"does=$1\n{show}", 1))
                done = self.call(*self.put_words(self.version(f"new {found}")))
                self.ends(done, 1, True)
                self.assertIn("systemctl does not say what runs", done.says)

    def test_take_in_the_middle_of_the_list(self):
        """It is written down, but it is not the last one. So this take has not come to its end."""
        self.there("one", "two", "three", taken=True)
        one, two, three = (made.name for made in self.chain)
        note = {"command": "take", "now": three, "before": two, "to": one, "made": True}
        (self.at / ".undo").write_text(json.dumps(note))
        self.ends(self.next_command(), 0, False)
        self.assertEqual((self.now(), (self.at / "before").readlink().name), (three, two))

    def test_first_take_that_is_done_stops_nothing(self):
        """The power goes when the first version is written down, and its note is still there."""
        made, kept, step = self.version("one"), self.keep(), 0
        given = self.take_input(made)
        while not self.taken():
            step += 1
            self.back_to(kept)
            self.steps("take", given=given, number=step, when="after")
        self.assertTrue(self.note())
        self.said()
        self.ends(self.next_command(), 0, False)
        self.assertEqual((self.now(), self.said()), (made.name, []))
