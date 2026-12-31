"""deploy/offered.py: a trust.json, the word of the auditor and a version come in. What is not right changes nothing."""
import contextlib
import io
import os
from datetime import timedelta
from pathlib import Path
from unittest import mock

from deploy import offered
from deploy import version
from deploy.offered_trial import AUDITOR
from deploy.offered_trial import DAY
from deploy.offered_trial import HOUR
from deploy.offered_trial import NOON
from deploy.offered_trial import PANEL
from deploy.offered_trial import PROGRAMS
from deploy.offered_trial import RELEASE
from deploy.offered_trial import RUN
from deploy.offered_trial import TRUST
from deploy.offered_trial import Trial
from deploy.offered_trial import sha256
from deploy.offered_trial import signature
from deploy.offered_trial import text
from deploy.offered_trial import the_trust
from deploy.offered_trial import the_version
from deploy.offered_trial import the_word

SECOND = timedelta(seconds=1)
PUT_BACK = "this machine was put back, and the owner has not said from where it goes on"
OLD_TRUST = "trust.json is older than the one that was here"
OLD_WORD = "the word about the newest version is older than one that was here"
THREE_DAYS = "the word about the newest version is more than three days old"
EPOCH = "this version belongs to another epoch"
MACHINE = "this version needs another machine"


class TheWay(Trial):
    def test_the_whole_way(self):
        files = the_version()
        checksum = sha256(files["version.json"])
        self.assertEqual(self.bring(the_trust()), "trust.json number 4 counts here.")
        self.assertEqual(self.bring(the_word(files)), "Version 57 is not here yet.")
        self.assertEqual(self.bring(files), "Version 57 waits for a yes.")
        self.assertEqual(self.bring(the_word(files)), "Version 57 is known here.")
        self.assertEqual(self.offered.waiting(), (57, checksum))
        waiting = self.base / ".waiting"
        self.assertEqual({path.name: path.read_bytes() for path in waiting.iterdir()}, files)
        self.assertEqual({path.name for path in self.base.iterdir()}, {".waiting", "counter.json"})
        counter = self.memory.counter()
        self.assertEqual((counter["number"], counter["newest"]), (56, text(NOON - HOUR)))
        before = self.state()
        ready = self.offered.ready(57, checksum)
        self.assertEqual((ready.name, ready.folder), (checksum[:40], waiting))
        self.assertEqual(ready.version, version.read_version(files["version.json"]))
        self.assertEqual(ready.counter, counter | {"number": 57})
        self.assertEqual(self.state(), before)

    def test_a_slow_messenger_holds_up_nobody(self):
        steps = []

        @contextlib.contextmanager
        def alone():
            steps.append("others wait")
            yield
            steps.append("others go on")

        def noted(name, does):
            return lambda *words: steps.append(name) or does(*words)

        stream = io.BytesIO(self.parcel(the_trust()))
        self.offered.signatures.by_owner = noted("by_owner", self.offered.signatures.by_owner)
        self.memory.save_counter = noted("save_counter", self.memory.save_counter)
        with mock.patch.object(offered.parcel, "receive", noted("receive", offered.parcel.receive)):
            self.offered.take_in(stream, alone)
        self.assertEqual(steps, ["receive", "others wait", "by_owner", "save_counter", "others go on"])

    def test_somebody_else_is_at_work(self):
        busy = mock.Mock(side_effect=version.Wrong("somebody else is at work"))
        self.refused("somebody else is at work", self.offered.take_in, io.BytesIO(self.parcel(the_trust())), busy)

    def test_what_is_missing(self):
        files = the_version()
        for one in (the_word(files), files):
            self.refused("there is no trust.json here yet", self.bring, one)
        self.bring(the_trust())
        self.refused("there is no word about the newest version here yet", self.bring, files)
        self.assertIsNone(self.offered.waiting())
        self.refused("no version waits for a yes", self.offered.ready, 57, sha256(files["version.json"]))
        self.refused("what arrives is no parcel", self.offered.take_in, io.BytesIO(b"{}\n"))


class ATrust(Trial):
    def test_a_newer_one_and_the_same_again(self):
        self.bring(the_trust())
        self.assertEqual(self.memory.counter(), {"form": 1, "epoch": 1, "went_back": [], "trust": 4, **TRUST["begin"]})
        before = self.state()
        self.assertEqual(self.bring(the_trust()), "trust.json number 4 counts here.")
        self.assertEqual(self.state(), before)
        self.assertEqual(self.bring(the_trust({("number",): 6})), "trust.json number 6 counts here.")
        self.assertEqual(self.memory.counter()["trust"], 6)
        for number in (4, 5):
            self.refused(OLD_TRUST, self.bring, the_trust({("number",): number}))
        self.refused("another trust.json with this number is here",
                     self.bring, the_trust({("number",): 6, ("until",): "2029-01-01T00:00:00Z"}))

    def test_one_that_does_not_count(self):
        self.refused("trust.json is not signed by the owner", self.bring, the_trust() | {"trust.json.sig": b"wrong"})
        self.refused("trust.json has ended", self.bring, the_trust({("until",): text(NOON - SECOND)}))
        self.assertEqual(self.bring(the_trust({("until",): text(NOON)})), "trust.json number 4 counts here.")

    def test_the_one_that_is_here_is_broken(self):
        changes = {"changed": lambda path: path.write_text("{}"), "for everybody": lambda path: path.chmod(0o666)}
        for name in ("trust.json", "trust.json.sig"):
            path = self.last / name
            for how, change in changes.items():
                with self.subTest(name, how=how):
                    self.bring(the_trust())
                    change(path)
                    self.refused(OLD_TRUST, self.bring, the_trust({("number",): 3}))
                    self.assertEqual(self.bring(the_trust()), "trust.json number 4 counts here.")
                    self.assertEqual(self.offered.trust(), TRUST)
                    self.assertEqual(path.stat().st_mode & 0o777, 0o644)

    def test_a_counter_that_is_gone(self):
        files = self.begin()
        for folder in (self.last, self.base):
            (folder / "counter.json").unlink()
        begin = NOON.replace(day=4, hour=2)
        self.refused(OLD_WORD, self.bring, the_word(files, time=begin - SECOND))
        self.assertEqual(self.bring(files), "Version 57 waits for a yes.")
        self.assertEqual(self.offered.ready(57, sha256(files["version.json"])).counter["number"], 57)
        self.refused(OLD_TRUST, self.bring, the_trust({("number",): 3}))

    def test_a_machine_that_was_put_back(self):
        files = self.begin()
        self.set_generation(3)
        self.refused(PUT_BACK, self.bring, files)
        self.bring(the_trust({("number",): 5, ("begin", "generation"): 3}))
        self.assertEqual(self.memory.counter()["generation"], 3)
        self.assertEqual(self.bring(files), "Version 57 waits for a yes.")


class AWord(Trial):
    def setUp(self):
        super().setUp()
        self.files = self.begin()

    def test_a_newer_one_and_the_same_again(self):
        before = self.state()
        self.assertEqual(self.bring(the_word(self.files)), "Version 57 is not here yet.")
        self.assertEqual(self.state(), before)
        self.bring(the_word(self.files, time=NOON))
        for folder in (self.last, self.base):
            self.assertEqual(self.memory.place(folder)["newest"], text(NOON))
        self.refused(OLD_WORD, self.bring, the_word(self.files, time=NOON - SECOND))

    def test_who_has_signed_it(self):
        for words in ({"repository": "other/yes"}, {"number": 2002}, {"workflow": RELEASE}):
            with self.subTest(words=words):
                self.refused(f"newest.json is not signed by {AUDITOR}", self.bring, the_word(self.files, **words))

    def test_the_time_that_it_names(self):
        made, minutes = NOON - HOUR / 2, timedelta(minutes=10)
        for far in (-minutes - SECOND, minutes + SECOND):
            self.refused("the word about the newest version was signed at another time than it says",
                         self.bring, the_word(self.files, {("made",): text(made)}, time=made + far))
        for far in (-minutes, minutes):
            self.bring(the_word(self.files, {("made",): text(made)}, time=made + far))
        self.refused("the clock is earlier than a signed word",
                     self.bring, the_word(self.files, time=NOON + minutes + SECOND))
        self.bring(the_word(self.files, time=NOON + minutes))

    def test_many_signatures(self):
        word = the_word(self.files, time=NOON)
        word["newest.jsonl"] = word["newest.jsonl"].ljust(1048576)
        self.bring(word)
        self.assertEqual((self.last / "newest.jsonl").read_bytes(), word["newest.jsonl"])

    def test_an_old_one_is_better_than_none(self):
        self.clock = NOON + 11 * DAY
        self.assertEqual(self.bring(the_word(self.files, time=NOON + DAY)), "Version 57 is not here yet.")
        self.refused(THREE_DAYS, self.bring, self.files)

    def test_what_is_known_here(self):
        self.bring(self.files)
        self.assertEqual(self.bring(the_word(self.files)), "Version 57 is known here.")
        self.assertEqual(self.bring(the_word(the_version(57, "other"))), "Version 57 is not here yet.")
        self.set_counter(number=58, went_back=[58])
        for number, answer in ((57, "known here"), (58, "known here"), (59, "not here yet")):
            self.assertEqual(self.bring(the_word(the_version(number, "new"))), f"Version {number} is {answer}.")
        self.set_counter(epoch=2, number=1, went_back=[])
        self.assertEqual(self.bring(the_word(the_version(59, "new"))), "Version 59 is known here.")


class AVersion(Trial):
    def rows(self):
        """What is wrong, its sentence, and the files. The word of the auditor is about these files each time."""
        good, other, another_commit = the_version(), the_version(58, "two"), "c" * 40
        unsigned = f"version.json is not signed by {PROGRAMS}"
        differs = "version.json names another run or another commit than its signature"
        yield "signatures of another version", unsigned, good | {"version.jsonl": other["version.jsonl"]}
        yield "another repository", unsigned, the_version(repository="other/programs")
        yield "another workflow", unsigned, the_version(workflow=".github/workflows/other.yml")
        yield "another number of the repository", unsigned, good | {
            "version.jsonl": signature(good["version.json"], number=1002)}
        yield "another run", differs, the_version(run=RUN + 1)
        yield "another commit in the signature", differs, the_version(commit=another_commit)
        for path in (("workflow", "commit"), ("parts", "programs", "commit")):
            yield "another " + ".".join(path), differs, the_version(changes={path: another_commit})
        changed = {"programs.tar.gz": b"changed"}
        yield "changed programs", "programs.tar.gz is not the one of this version", good | changed
        yield "the panel of another version", "panel.tar.gz is not the one of this version", good | {
            name: other[name] for name in ("panel.tar.gz", "panel.jsonl")}
        for sentence, signed_by in (
                (f"panel.tar.gz is not signed by {PANEL}", {"commit": "b" * 40}),
                ("panel.tar.gz was built out of another commit than version.json says",
                 {"repository": PANEL, "number": 1002, "commit": another_commit})):
            yield "another panel", sentence, good | {"panel.jsonl": signature(good["panel.tar.gz"], **signed_by)}
        for start, end in ((4, 5), (1, 2)):
            yield "another machine", MACHINE, the_version(changes={("machine",): {"from": start, "to": end}})
        yield "a check is missing", f"the check gates has not looked at {PROGRAMS}", the_version(
            changes={("tested", PROGRAMS, "checks"): {"build": 1}})

    def test_what_is_refused(self):
        waits = self.begin(the_version(57, "waits"))
        self.bring(waits)
        for number, (what, sentence, files) in enumerate(self.rows()):
            with self.subTest(what):
                self.bring(the_word(files, time=NOON - HOUR + number * SECOND))
                self.refused(sentence, self.bring, files)
        self.assertEqual(self.offered.waiting(), (57, sha256(waits["version.json"])))

    def test_only_the_newest_one(self):
        files, sentence = self.begin(), "this is not the newest version"
        for other in (the_version(56, "old"), the_version(57, "other")):
            self.refused(sentence, self.bring, other)
        self.bring(the_word(files, {("run",): RUN + 1}))
        self.refused(sentence, self.bring, files)

    def test_a_newer_one_takes_its_place(self):
        self.bring(self.begin())
        files = the_version(58, "two")
        self.bring(the_word(files, time=NOON))
        self.assertEqual(self.bring(files), "Version 58 waits for a yes.")
        self.assertEqual(self.offered.waiting(), (58, sha256(files["version.json"])))
        self.assertEqual({path.name for path in self.base.iterdir()}, {".waiting", "counter.json"})
        self.assertEqual((self.base / ".waiting" / "panel.tar.gz").read_bytes(), files["panel.tar.gz"])

    def test_it_is_on_the_disk(self):
        files, steps, rename = self.begin(), [], Path.rename
        self.addCleanup(os.umask, os.umask(0))

        def fsync(number):
            steps.append(("fsync", Path(os.readlink(f"/proc/self/fd/{number}"))))

        def renames(path, target):
            steps.append(("rename", path, target))
            self.assertEqual(path.stat().st_mode & 0o777, 0o755)
            self.assertEqual({one.stat().st_mode & 0o777 for one in path.iterdir()}, {0o644})
            return rename(path, target)

        with mock.patch.object(offered.os, "fsync", fsync), mock.patch.object(offered.Path, "rename", renames):
            self.bring(files)
        came = self.base / f".incoming-{os.getpid()}"
        expected = [("fsync", came / name) for name in files]
        expected += [("fsync", came), ("rename", came, self.base / ".waiting"), ("fsync", self.base)]
        self.assertEqual([step for step in steps if step[1].is_relative_to(self.base)], expected)

    def test_a_stop_while_it_takes_its_place(self):
        first, second, rename = self.begin(), the_version(58, "two"), Path.rename
        self.bring(first)
        self.bring(the_word(second, time=NOON))
        for good, waits in ((0, (57, sha256(first["version.json"]))), (1, None)):
            left = [None] * good + [KeyboardInterrupt()]

            def stops(path, target, left=left):
                error = left.pop(0)
                if error:
                    raise error
                return rename(path, target)

            with self.subTest(good=good), mock.patch.object(offered.Path, "rename", stops):
                self.assertRaises(KeyboardInterrupt, self.bring, second)
            self.assertEqual(self.offered.waiting(), waits)
        self.assertEqual(self.bring(second), "Version 58 waits for a yes.")


class AYes(Trial):
    def setUp(self):
        super().setUp()
        self.files = self.begin()
        self.bring(self.files)
        self.yes = 57, sha256(self.files["version.json"])

    def test_another_version(self):
        for number, checksum in ((56, self.yes[1]), (57, "0" * 64), (57, self.yes[1][:40])):
            with self.subTest(number=number, checksum=checksum):
                self.refused("the yes is for another version", self.offered.ready, number, checksum)

    def test_time_has_passed(self):
        self.clock = NOON - HOUR + 3 * DAY
        self.offered.ready(*self.yes)
        self.clock += SECOND
        self.refused(THREE_DAYS, self.offered.ready, *self.yes)

    def test_what_waits_has_changed(self):
        sentences = {
            "programs.tar.gz": "programs.tar.gz is not the one of this version",
            "panel.tar.gz": "panel.tar.gz is not the one of this version",
            "version.jsonl": f"version.json is not signed by {PROGRAMS}",
            "panel.jsonl": f"panel.tar.gz is not signed by {PANEL}",
        }
        for name, sentence in sentences.items():
            with self.subTest(name):
                path = self.base / ".waiting" / name
                path.write_bytes(signature(b"something else"))
                self.refused(sentence, self.offered.ready, *self.yes)
                path.write_bytes(self.files[name])
                self.offered.ready(*self.yes)

    def test_what_the_machine_knows_has_changed(self):
        self.set_generation(3)
        self.refused(PUT_BACK, self.offered.ready, *self.yes)
        self.set_generation(2)
        self.set_counter(number=57)
        self.refused("this version is not newer than one that was here", self.offered.ready, *self.yes)
        self.bring(the_trust({("number",): 5, ("epoch",): 2}))
        self.refused(EPOCH, self.offered.ready, *self.yes)
        (self.last / "newest.jsonl").write_bytes(signature(b"something else"))
        self.refused(f"newest.json is not signed by {AUDITOR}", self.offered.ready, *self.yes)
        (self.last / "trust.json.sig").write_text("somebody")
        self.refused("trust.json is not signed by the owner", self.offered.ready, *self.yes)


class Back(Trial):
    def test_which_version_may_run_again(self):
        self.begin()
        self.set_counter(number=57, went_back=[55])
        self.clock = NOON + 90 * DAY
        folder = self.base / ("d" * 40)
        folder.mkdir()
        cases = [
            ("this version was not well here", the_version(55)), ("this version never ran here", the_version(58)),
            (EPOCH, the_version(56, changes={("epoch",): 2})),
            (MACHINE, the_version(56, changes={("machine", "from"): 4})),
        ]
        for sentence, files in cases:
            (folder / "version.json").write_bytes(files["version.json"])
            with self.subTest(sentence):
                self.refused(sentence, self.offered.may_go_back, folder.name)
        (folder / "version.json").write_bytes(the_version(56)["version.json"])
        self.assertIsNone(self.offered.may_go_back(folder.name))
        self.set_generation(3)
        self.refused(PUT_BACK, self.offered.may_go_back, folder.name)

    def test_one_that_came_without_a_list(self):
        (self.base / ("d" * 40)).mkdir()
        self.assertIsNone(self.offered.may_go_back("d" * 40))
