"""deploy/house_look.py: each thing that is not as it was left is one sentence, and no command waits for the look."""
import datetime
import fcntl
import json
import os
import sys
import threading
import time

from deploy import left
from deploy import version
from deploy.offered_trial import TRUST
from deploy.offered_trial import changed
from deploy.offered_trial import text
from deploy.release_trial import Line
from deploy.release_trial import REPO
from security.run_program import run_program

WELL = "Everything is as it was left.\n"
STUCK = "a command has not come to a good end for more than 20 minutes"
PUT_BACK = "this machine was put back, and the owner has not said from where it goes on"
UNITS = ("house.service", "hue-reader.service", "house-settle.service", "house-look.service", "house-look.timer",
         "caddy.service", "nftables.service")
RULES = "table inet house {\n\tchain output {\n\t\tpolicy accept;\n\t}\n}\n"
# Stands in front of the played systemctl of release_trial.py. What is loaded stands in a file, all the rest goes on.
SYSTEMCTL = """#!/bin/sh
case $2 in --property=Id,LoadState*) cat "${0%/*}/loaded"; exit "$(cat "${0%/*}/end")" ;; esac
exec "${0%/*}/systemctl" "$@"
"""
NFT = """#!/bin/sh
cat "${0%/*}/rules"
[ ! -f "${0%/*}/meanwhile" ] || sh "${0%/*}/meanwhile"
"""


class Looks(Line):
    def setUp(self):
        super().setUp()
        self.there("one", "two")
        self.old, self.new = (made.name for made in self.chain)
        left.write(self.last, self.at)
        self.start, self.etc = self.root / "start", self.root / "etc"
        self.files = {
            self.root / "loaded": "\n".join(f"Id={unit}\nUser=root\nNeedDaemonReload=no\n" for unit in UNITS),
            self.root / "rules": RULES, self.root / "end": "0", self.start / "generation": "2\n",
            self.etc / "hosts": "one\n", self.etc / "house/settings.json": "{}\n", self.etc / "caddy/home.crt": "two\n",
            self.etc / "house/owner.list": "house/settings.json\ncaddy/\n\n",
        }
        for path, words in self.files.items():
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(words)
        for name, words in (("looks-systemctl", SYSTEMCTL), ("nft", NFT)):
            (self.root / name).write_text(words)
            (self.root / name).chmod(0o755)
        self.assertEqual(self.good("installed"), "From now on the machine has to stay like this.\n")
        self.said()

    def command(self, *words):
        if words[0] not in ("look", "installed"):
            return super().command(*words)
        options = {
            "--at": self.at, "--last": self.last, "--start": self.start, "--etc": self.etc, "--nft": self.root / "nft",
            "--settings": self.root / "settings.json", "--systemctl": self.root / "looks-systemctl",
            "--proc": self.root / "proc", "--groups": self.root / "groups",
        }
        words = [*(word for option in options.items() for word in option), *words]
        return [sys.executable, "deploy/house_look.py", *map(str, words)]

    def write(self, name, words):
        (self.root / name).write_text(words)

    def says(self, *sentences):
        """It says exactly this, and it has changed nothing and started nothing."""
        before = self.everything()
        done = self.call("look")
        lines = "".join(f"{one}\n" for one in sentences)
        self.assertEqual((done.code, done.says), (1 if sentences else 0, lines or WELL))
        self.assertEqual((self.everything(), self.said()), (before, []))

    def everything(self):
        folders = self.at, self.last, self.etc, self.start
        paths = [path for folder in folders for path in sorted(folder.rglob("*"))]
        return {str(path): (path.lstat().st_ino, path.lstat().st_mtime_ns, path.lstat().st_ctime_ns) for path in paths}

    def note(self, minutes, **words):
        """A command has begun so many minutes ago, and nobody has seen its end."""
        note = {"command": "put", "now": self.new, "before": self.old, "to": self.old, "made": False} | words
        path = self.at / ".undo"
        path.write_text(json.dumps(note))
        os.utime(path, (time.time() - minutes * 60,) * 2)

    def remembers(self, last=None, base=None, trust=None):
        """The machine remembers something, with these changes in each of the two places and in trust.json."""
        now = datetime.datetime.now(datetime.timezone.utc)
        counter = {"form": 1, "generation": 2, "epoch": 1, "number": 57, "went_back": [], "trust": 4}
        counter["newest"] = text(now)
        for folder, words in ((self.last, last), (self.at, base)):
            (folder / "counter.json").write_bytes(version.write_counter(counter | (words or {})))
        far = {("until",): text(now + datetime.timedelta(days=31))}
        (self.last / "trust.json").write_bytes(changed(TRUST, far | (trust or {})))
        return now


class OneOfEach(Looks):
    def test_everything_is_as_it_was_left(self):
        """Also with many files in /etc, so that the list of the machine is a large one."""
        self.says()
        self.assertEqual((self.last / "look").stat().st_mode & 0o777, 0o700)
        for number in range(600):
            (self.etc / f"file-{number}").touch()
        self.good("installed")
        self.assertGreater((self.last / "look/machine.json").stat().st_size, 65536)
        self.says()

    def test_the_way_a_unit_starts_it(self):
        """With -I Python does not look for other files beside the program."""
        done = run_program(["/usr/bin/python3", "-I", "-B", *self.command("look")[1:]], timeout=60, text=True,
                           capture_output=True, cwd=REPO)
        self.assertEqual((done.returncode, done.stdout), (0, WELL), done.stderr)

    def test_one_change_of_each_kind(self):
        program, names = self.at / self.old / "house", self.etc / "house/owner.list"
        rows = {
            f"{self.old}: house has other content": lambda: program.write_text("changed\n"),
            f"before leads to nothing, and the last command has left it at {self.old}": (self.at / "before").unlink,
            "hue-reader.service does not run": (self.root / "units/hue-reader.service").unlink,
            "systemd has loaded another User for caddy.service": lambda: self.loads("caddy.service", "=root", "=x"),
            "systemd would load something else for house.service now":
                lambda: self.loads("house.service", "=no", "=yes"),
            "the kernel has other rules in the table inet house":
                lambda: self.write("rules", RULES.replace("accept", "drop")),
            "/etc/hosts has other content": lambda: self.write("etc/hosts", "two\n"),
            "/etc/cron.d is new": (self.etc / "cron.d").mkdir,
            "/etc/house/owner.list has other content": lambda: names.write_text(f"{names.read_text()}hosts\n"),
        }
        kept = self.keep()
        files = self.files | {path: path.read_text() for path in (self.root / "units").iterdir()}
        for sentence, change in rows.items():
            with self.subTest(sentence=sentence):
                change()
                self.says(sentence)
                self.back_to(kept)
                for path, words in files.items():
                    path.write_text(words)
                if (self.etc / "cron.d").exists():
                    (self.etc / "cron.d").rmdir()
                self.says()

    def loads(self, unit, old, new):
        """systemd has loaded something else for this unit."""
        blocks = (self.root / "loaded").read_text().split("\n\n")
        self.write("loaded", "\n\n".join(one.replace(old, new) if f"Id={unit}\n" in one else one for one in blocks))

    def test_what_belongs_to_the_home(self):
        (self.etc / "house/settings.json").write_text("changed\n")
        (self.etc / "caddy/home.crt").write_text("changed\n")
        self.says()
        (self.etc / "caddy/home.crt").unlink()
        (self.etc / "caddy/home.key").write_text("new\n")
        (self.etc / "caddy").chmod(0o700)
        self.says()
        (self.etc / "caddyfile").write_text("no part of the folder\n")
        (self.etc / "house/settings.json.old").write_text("another file\n")
        self.says("/etc/caddyfile is new", "/etc/house/settings.json.old is new")

    def test_the_list_of_the_home_changes(self):
        names = self.etc / "house/owner.list"
        names.write_text("caddy/\nhosts\nhouse/\n")
        (self.etc / "hosts").write_text("two\n")
        (self.etc / "house/settings.json").write_text("changed\n")
        self.says("/etc/house/owner.list has other content")
        names.write_text("caddy/\nhosts\n")
        self.says("/etc/house/owner.list has other content", "/etc/house/settings.json has other content")
        names.unlink()
        (self.etc / "caddy/home.crt").unlink()
        self.says("/etc/caddy/home.crt is gone", "/etc/hosts has other content", "/etc/house/owner.list is gone",
                  "/etc/house/settings.json has other content")

    def test_installed_makes_it_right(self):
        (self.etc / "hosts").write_text("two\n")
        (self.root / "rules").write_text("")
        self.says("the kernel has lost the table inet house", "/etc/hosts has other content")
        self.good("installed")
        self.says()

    def test_a_part_that_cannot_be_looked_at(self):
        """It says that, and the parts before it and behind it are looked at all the same."""
        (self.at / self.old / "house").write_text("changed\n")
        self.remembers({"number": 58})
        before, after = f"{self.old}: house has other content", "the counter is not the same in both places"
        self.write("end", "1")
        self.says(before, "looks-systemctl does not say what is loaded", after)
        self.write("end", "0")
        path = self.last / "look" / "machine.json"
        for words in ("{}", "[]", "no JSON", '{"loaded": {"units": {}, "tables": {}}, "etc": []}'):
            with self.subTest(words):
                path.write_text(words)
                self.assertEqual(self.call("look").says.splitlines()[-2:], ["the list for machine is not right", after])
        path.unlink()
        self.says(before, "nobody has said yet how the machine has to be (installed)", after)
        (self.last / "left.json").unlink()
        self.says("there is no list of what the last command has left",
                  "nobody has said yet how the machine has to be (installed)", after)


class Remembers(Looks):
    def test_what_the_machine_remembers(self):
        self.remembers()
        self.says()
        now = self.remembers({"number": 58})
        self.says("the counter is not the same in both places")
        old = {"newest": text(now - datetime.timedelta(days=3, hours=1))}
        self.remembers(old, old)
        self.says("no word about the newest version has come for more than three days")
        until = text(now + datetime.timedelta(days=29))
        self.remembers(trust={("until",): until})
        self.says(f"trust.json ends at {until}")
        for broken in (self.at, self.last):
            self.remembers()
            (broken / "counter.json").write_text("{")
            says = self.call("look").says.splitlines()
            self.assertEqual((len(says), says[0].startswith("the counter is not right")), (1, True), says)
        (self.start / "generation").write_text("3\n")  # The other place is looked at all the same.
        self.assertEqual(self.call("look").says.splitlines(), [says[0], PUT_BACK])
        (self.at / "counter.json").unlink()
        says = self.call("look").says.splitlines()
        self.assertEqual(says[1:], ["the counter cannot be read in any of its two places"])

    def test_a_machine_that_was_put_back(self):
        self.remembers()
        for word in ("3\n", "", None):
            path = self.start / "generation"
            path.unlink() if word is None else path.write_text(word)
            self.says(PUT_BACK)

    def test_a_clock_that_was_set_back(self):
        self.remembers()
        path = self.start / "clock.json"
        path.write_text(json.dumps({"clock": time.time() + 700, "running": time.clock_gettime(time.CLOCK_BOOTTIME)}))
        self.says("the clock is earlier than the time that this machine has counted")


class AtWork(Looks):
    def test_a_command_that_has_not_seen_its_end(self):
        (self.at / self.old / "house").write_text("changed\n")
        (self.root / "units/hue-reader.service").unlink()
        self.note(19)
        self.says()
        self.note(21)
        self.says(STUCK)
        self.note(21, to="x")
        self.says(STUCK, ".undo does not fit what lies here")

    def test_a_command_at_work(self):
        (self.etc / "hosts").write_text("two\n")
        with (self.at / ".release.lock").open("rb") as lock:
            fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
            done = self.call("look")
            self.assertEqual((done.code, done.says), (0, "A command is at work, so nobody can say it now.\n"))
            self.note(21)
            done = self.call("look")
            self.assertEqual((done.code, done.says), (1, f"{STUCK}\n"))

    def test_a_command_that_comes_meanwhile(self):
        """Half of what it sees is new then, so it says nothing, also not what is really wrong."""
        self.remembers()
        (self.etc / "hosts").write_text("two\n")
        for path in (self.at / "counter.json", self.last / "left.json"):
            (self.root / "meanwhile").write_text(f"cp {path} {path}.new\nmv {path}.new {path}\n")
            done = self.call("look")
            self.assertEqual((done.code, done.says), (0, "A command is at work, so nobody can say it now.\n"))

    def test_nobody_waits_for_it(self):
        """It looks for three seconds and more, and meanwhile a command works."""
        said, self.speed = [], 1
        looks = threading.Thread(target=lambda: said.append(self.call("look")))
        looks.start()
        time.sleep(1.5)
        self.assertIn("Running now", self.good("shows"))
        looks.join(timeout=60)
        self.assertEqual((said[0].code, said[0].says), (0, WELL))


class Once(Looks):
    def tells(self, *lines):
        """It says exactly these lines to the journal, and it ends with a 0."""
        done = self.call("look", "--said", self.root / "said.json")
        self.assertEqual((done.code, done.says), (0, "".join(f"{line}\n" for line in lines)))
        return json.loads((self.root / "said.json").read_text())

    def test_each_thing_is_said_once(self):
        hosts, more = self.etc / "hosts", self.etc / "more"
        self.tells()
        hosts.write_text("two\n")
        self.tells("<2>/etc/hosts has other content")
        self.tells()
        more.write_text("")
        self.assertEqual(self.tells("<2>/etc/more is new"), ["/etc/hosts has other content", "/etc/more is new"])
        hosts.write_text("one\n")
        self.tells("<5>This is over: /etc/hosts has other content")
        with (self.at / ".release.lock").open("rb") as lock:
            fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
            self.assertEqual(self.tells(), ["/etc/more is new"])
            self.note(21)
            self.assertEqual(self.tells(f"<2>{STUCK}"), [STUCK, "/etc/more is new"])
            self.assertEqual(self.tells(), [STUCK, "/etc/more is new"])
            (self.at / ".undo").unlink()
            self.tells(f"<5>This is over: {STUCK}")  # That one is known also while a command is at work.
        self.assertEqual(self.tells(), ["/etc/more is new"])
        for broken in ("{", '{"a": 1}', "[1]"):
            (self.root / "said.json").write_text(broken)
            self.tells("<2>/etc/more is new")

