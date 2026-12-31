"""What a version that was started has to show, and when a service that was stopped is quiet."""
import json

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
        words, before = self.put_words(self.version("three")), self.state()
        self.said()
        wrong = ("{", "[]", '{"readers": 7}', '{"readers": [7]}', '{"readers": [{}]}', '{"port": 1, "port": 1}')
        for text in (*wrong, None):
            with self.subTest(text=text):
                path = self.root / "settings.json"
                path.write_text(text) if text else path.unlink()
                done = self.call(*words)
                self.ends(done, 1, False)
                self.assertIn("the settings of the house cannot be read", done.says)
                self.assertEqual((self.state(), self.said()), (before, []))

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
        for path in (groups / "cgroup.controllers", groups / "system.slice" / READER / "cgroup.events"):
            with self.subTest(path=path.name):
                self.back_to(kept)
                path.unlink() if path.exists() else path.mkdir(parents=True)
                made = self.version(path.name)
                self.dead.add(made.name)
                done = self.call(*self.put_words(made))
                self.ends(done, 1, True)
                self.assertIn("systemctl does not say what runs", done.says)
                (groups / "cgroup.controllers").touch()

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
                self.assertIn("--although-silent goes only with put, take and back", done.says)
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
