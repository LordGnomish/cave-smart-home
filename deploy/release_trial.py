"""What the tests of deploy/house_release.py share: two folders of root, a played house, archives, and what a job sends.

There is no test in here. Each test gets new folders and a new house, and they go away at its end.
"""
import hashlib
import http.server
import io
import json
import os
import re
import shutil
import sys
import tarfile
import tempfile
import threading
import types
import unittest
from pathlib import Path

from security.run_program import run_program

REPO = Path(__file__).resolve().parents[1]
COMMIT = re.compile(r"[0-9a-f]{40}")
ENDPOINT = "/api/home/v2/names"
READER_USER = 491
WHO = "Test <test@example.com> 1700000000 +0000"
# Starts the program, and counts each step that the disk keeps. At the step with this number the program gets a
# `kill -9`, right before it or right after it, or the disk says that it does not work. So each place where a stop could
# do harm is tried, and none by chance.
# Its clock runs faster, so the 15 seconds for a sign of life are over at once.
STOPS = """
import os, runpy, signal, sys, time
number, when, says, speed, *sys.argv = int(sys.argv[1]), *sys.argv[2:4], int(sys.argv[4]), *sys.argv[5:]
now, sleep = time.monotonic, time.sleep
time.monotonic, time.sleep = lambda: now() * speed, lambda seconds: sleep(seconds / speed)
steps = 0
def counted(does):
    def step(*words, **more):
        global steps
        steps += 1
        ends = steps == number
        if ends and when == "before":
            os.kill(os.getpid(), signal.SIGKILL)
        if ends and when == "fails":
            raise OSError(5, "the disk has a fault")
        try:
            return does(*words, **more)
        finally:
            if ends:
                os.kill(os.getpid(), signal.SIGKILL)
    return step
for name in ("fsync", "link", "mkdir", "rename", "replace", "rmdir", "symlink", "unlink"):
    setattr(os, name, counted(getattr(os, name)))
try:
    runpy.run_path(sys.argv[0], run_name="__main__")
finally:
    with open(says, "w") as out:
        out.write(str(steps))
"""

# A played systemctl, in a folder with these: units/NAME holds the number of the main process of that unit,
# proc/NUMBER/exe leads to its program, and calls has a line for each call. Each `restart` or `stop` takes the first
# word out of plan, if there is one: `fail` does nothing and ends with 1, `ignored` does nothing and ends with 0,
# `reader-dies` starts both, but the reader has another process at each look, and a number is what the house answers
# from then on.
# While a unit has no main process, left/UNIT says the rest, if it is there: its state, its control process, and the
# group of its processes. What the kernel says about that group lies in groups/.
# A `restart` that nobody has asked for with the second lock is a line of its own in calls, and looks has the time of
# each `show`.
SYSTEMCTL = """#!/bin/sh
here=${0%/*}
echo "$*" >> "$here/calls"
does=$1
shift
process() {
    read -r number < "$here/number"
    number=$((number + 1))
    echo "$number" > "$here/number"
    mkdir "$here/proc/$number"
    ln -s "$(readlink "$here/at/now" | sed "s|^|$here/at/|")/${1%.service}" "$here/proc/$number/exe"
}
word=
[ "$does" = show ] && date +%s.%N >> "$here/looks"
[ "$does" = restart ] && flock -n "$here/at/.release.start" true && echo "nobody asks for this start" >> "$here/calls"
if [ "$does" = restart ] || [ "$does" = stop ]; then
    if [ -s "$here/plan" ]; then
        read -r word rest < "$here/plan"
        echo "$rest" > "$here/plan"
    fi
fi
case $word in
    fail) exit 1 ;;
    ignored) exit 0 ;;
    [0-9]*) echo "$word" > "$here/answer" ;;
esac
for unit in "$@"; do
    case $unit in *.service) ;; *) continue ;; esac
    case $does in
        stop) rm -f "$here/units/$unit" ;;
        restart)
            [ -L "$here/at/now" ] || exit 1
            process "$unit"
            [ "$word" = reader-dies ] && [ "$unit" = hue-reader.service ] && number=dies
            echo "$number" > "$here/units/$unit" ;;
        show)
            number=0
            [ -f "$here/units/$unit" ] && read -r number < "$here/units/$unit"
            [ "$number" = dies ] && process "$unit"
            state=active control=0 group="/system.slice/$unit"
            [ "$number" = 0 ] && state=inactive group=
            [ "$number" = 0 ] && [ -f "$here/left/$unit" ] && read -r state control group < "$here/left/$unit"
            printf 'MainPID=%s\nControlPID=%s\nId=%s\nActiveState=%s\n' "$number" "$control" "$unit" "$state"
            printf 'ControlGroup=%s\n\n' "$group" ;;
    esac
done
"""


def archive(files):
    """A .tar.gz with these ordinary files, as bytes."""
    packed = io.BytesIO()
    with tarfile.open(fileobj=packed, mode="w:gz") as bundle:
        for name, data in files.items():
            info = tarfile.TarInfo(name)
            info.size, info.mode = len(data), 0o755
            bundle.addfile(info, io.BytesIO(data))
    return packed.getvalue()


def git_object(kind, content):
    return b"%s %d\0" % (kind.encode(), len(content)) + content


def number(kind, content):
    """The number that git gives to this object."""
    return hashlib.sha1(git_object(kind, content), usedforsecurity=False).hexdigest()


def tree(*entries):
    return b"".join(f"{mode} {name}\0".encode() + bytes.fromhex(found) for mode, name, found in entries)


def pack(parts, link=None):
    """The tar that `take` reads, out of pairs of a name and its bytes. The file named `link` becomes a link."""
    packed = io.BytesIO()
    with tarfile.open(fileobj=packed, mode="w") as bundle:
        for name, data in parts:
            info = tarfile.TarInfo(name)
            if name == link:
                info.type, info.linkname = tarfile.SYMTYPE, "nowhere"
            else:
                info.size = len(data)
            bundle.addfile(info, io.BytesIO(data))
    return packed.getvalue()


class Version:
    """Both archives of one version, and everything that a job sends together with them."""

    def __init__(self, seed="one"):
        self.programs = archive({name: f"{name} {seed}\n".encode() for name in ("house", "hue-reader")})
        self.panel = archive({"index.html": f"panel {seed}\n".encode()})
        sums = {"programs": self.programs, "panel": self.panel}
        self.set_release({part: {"commit": "0" * 40, "sha256": hashlib.sha256(data).hexdigest()}
                          for part, data in sums.items()})

    def set_release(self, release, services="40000", house=True, mode="100644"):
        """Another release.json (an object or bytes), or trees of another shape around it."""
        self.release = release if isinstance(release, bytes) else json.dumps(release).encode()
        lowest = tree((mode, "release.json", number("blob", self.release)))
        middle = tree(("40000", "house", number("tree", lowest))) if house else tree()
        self.trees = [tree((services, "services", number("tree", middle))), middle, lowest]

    def commit(self, parents=(), message="a commit"):
        """One commit of this version, and its number."""
        lines = [f"tree {number('tree', self.trees[0])}", *(f"parent {parent}" for parent in parents)]
        content = "\n".join([*lines, f"author {WHO}", f"committer {WHO}", "", message, ""]).encode()
        return content, number("commit", content)

    def parts(self, *commits):
        """The seven files in their order. The newest commit comes first, and after it the ones before it."""
        names = ["commits", "tree-1", "tree-2", "tree-3", "release.json", "programs.tar.gz", "panel.tar.gz"]
        chain = b"".join(git_object("commit", content) for content in commits)
        return dict(zip(names, [chain, *self.trees, self.release, self.programs, self.panel], strict=True))


class House(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        self.server.asked.append(self.path)
        self.send_response(self.server.trial.status() if self.path == ENDPOINT else 404)
        self.end_headers()

    def log_message(self, *args):
        pass


@unittest.skipUnless(os.geteuid() == 0, "the tests of the release program need root")
class Trial(unittest.TestCase):
    """`at` is the folder of the versions, `last` the one of the list, and `answer` what the played house says."""

    speed = 100

    def setUp(self):
        folder = tempfile.TemporaryDirectory(prefix="house-release-test-")
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)
        self.at, self.last = self.root / "at", self.root / "last"
        self.systemctl = self.root / "systemctl"
        self.systemctl.write_text(SYSTEMCTL)
        self.systemctl.chmod(0o700)
        for path in (self.at, self.last, *(self.root / name for name in ("units", "proc", "left", "groups"))):
            path.mkdir()
        (self.root / "groups" / "cgroup.controllers").touch()
        self.set_up(READER_USER)
        (self.root / "number").write_text("100\n")
        self.house = http.server.ThreadingHTTPServer(("127.0.0.1", 0), House)
        self.house.trial, self.house.asked = self, []
        self.answer = 401
        thread = threading.Thread(target=self.house.serve_forever, daemon=True)
        thread.start()
        self.addCleanup(thread.join, timeout=5)
        self.addCleanup(self.house.server_close)
        self.addCleanup(self.house.shutdown)

    def status(self):
        return self.answer

    def command(self, *words):
        options = ["--at", self.at, "--last", self.last]
        options += ["--port", self.house.server_port, "--systemctl", self.systemctl, "--proc", self.root / "proc"]
        options += ["--groups", self.root / "groups", "--settings", self.root / "settings.json"]
        return [sys.executable, "deploy/house_release.py", *map(str, options), *map(str, words)]

    def call(self, *words, given=b"", timeout=60, number=0, when="never"):
        """One command with this input, and a stop at the step with this number. `says` is everything that it has said,
        and `steps` how many steps it had, if it has come to an end."""
        count = self.root / "steps"
        count.unlink(missing_ok=True)
        runner = [sys.executable, "-c", STOPS, str(number), when, str(count), str(self.speed)]
        command = runner + self.command(*words)[1:]
        done = run_program(command, timeout=timeout, input=given, capture_output=True, cwd=REPO)
        calls = self.root / "calls"
        self.assertNotIn("nobody asks for this start", calls.read_text() if calls.exists() else "")
        steps = int(count.read_text()) if count.exists() else None
        return types.SimpleNamespace(code=done.returncode, says=(done.stdout + done.stderr).decode(), steps=steps)

    def steps(self, *words, given=b"", number=0, when="before"):
        """The same. Gives back the end of the program, and how many steps a whole run has."""
        done = self.call(*words, given=given, number=number, when=when)
        return done.code, done.steps

    def plan(self, *words):
        """What the played systemctl does at the next calls that start or stop something, one word for each of them."""
        (self.root / "plan").write_text(" ".join(words) + "\n")

    def set_up(self, *users):
        """The settings of the house name these users as its readers."""
        readers = {"readers": [{"user": user, "things": ["lamp-1"]} for user in users]} if users else {}
        path = self.root / "settings.json"
        path.write_text(json.dumps({"port": 8080} | readers))
        path.chmod(0o640)

    def left(self, unit, state="inactive", control=0, group="", populated=None):
        """What is left of this unit when it has no main process any more: what systemd says, and what the kernel says
        about the processes in its group, 0 or 1. None: the group is gone."""
        (self.root / "left" / unit).write_text(f"{state} {control} {group}\n")
        shutil.rmtree(self.root / "groups" / "system.slice", ignore_errors=True)
        if populated is not None:
            events = self.root / "groups" / (group or f"/system.slice/{unit}").lstrip("/") / "cgroup.events"
            events.parent.mkdir(parents=True, exist_ok=True)
            events.write_text(f"populated {populated}\nfrozen 0\n")

    def said(self):
        """Every call of the played systemctl since the last look that starts or stops something."""
        path = self.root / "calls"
        lines = path.read_text().splitlines() if path.exists() else []
        path.unlink(missing_ok=True)
        return [line for line in lines if not line.startswith("show ")]

    def runs(self):
        """Which version each of the two programs runs from. One that does not run is not in it."""
        found = {}
        for path in (self.root / "units").iterdir():
            number = path.read_text().strip()
            program = self.root / "proc" / number / "exe"
            found[path.stem] = "dies" if number == "dies" else program.readlink().parent.name
        return found

    def keep(self):
        """Puts both folders aside. `back_to` brings them back as they were."""
        kept = Path(tempfile.mkdtemp(dir=self.root))
        for folder in (self.at, self.last):
            shutil.copytree(folder, kept / folder.name, symlinks=True)
        return kept

    def back_to(self, kept):
        for folder in (self.at, self.last):
            shutil.rmtree(folder)
            shutil.copytree(kept / folder.name, folder, symlinks=True)

    def good(self, *words, given=b""):
        """A command that has to end with a 0. Gives back what it has said."""
        done = self.call(*words, given=given)
        self.assertEqual(done.code, 0, done.says)
        return done.says

    def put(self, name, version):
        """`put` for a version of its own: both archives go onto the disk first."""
        words = ["put", name]
        for part, data in (("programs", version.programs), ("panel", version.panel)):
            path = self.root / f"{part}.tar.gz"
            path.write_bytes(data)
            words += [path, hashlib.sha256(data).hexdigest()]
        return self.call(*words)

    def take(self, parts):
        """`take` with these parts: a dict of the seven files, or pairs of a name and its bytes."""
        return self.call("take", given=pack(parts.items() if isinstance(parts, dict) else parts))

    def taken(self):
        path = self.last / "taken"
        return path.read_text().splitlines() if path.is_file() else []

    def note(self):
        """Whether the note of a command that has not come to a good end is there."""
        return os.path.lexists(self.at / ".undo")

    def shown(self):
        """Every version that `shows` names."""
        return set(re.findall(r"[0-9a-f]{40}", self.good("shows")))

    def state(self):
        """What lies in both folders, but not the files for the locks: where a link leads, the checksum of a file."""
        found = {}
        for folder in (self.at, self.last):
            for path in sorted(folder.rglob("*")):
                if path.is_symlink():
                    found[str(path)] = os.readlink(path)
                elif path.name not in (".release.lock", ".release.start", ".offer.lock"):
                    found[str(path)] = hashlib.sha256(path.read_bytes()).hexdigest() if path.is_file() else None
        return found

    def versions_only(self):
        """The state without the notes and the pieces of the program, whose names begin with a point."""
        return {path: what for path, what in self.state().items() if "/." not in path}


class Line(Trial):
    """Versions that come one after the other, by `put` or by `take`, and that can be dead."""

    def setUp(self):
        super().setUp()
        self.dead, self.versions, self.chain = set(), {}, []

    def status(self):
        return 500 if self.now() in self.dead else 401

    def now(self):
        link = self.at / "now"
        return link.readlink().name if link.is_symlink() else None

    def version(self, seed):
        """The next version. Its commit comes after the one of the version before it."""
        made = Version(seed)
        made.content, made.name = made.commit(self.chain[-1:] and [self.chain[-1].name])
        parts = {"house": "house", "hue-reader": "hue-reader", "panel/index.html": "panel"}
        made.files = {path: f"{word} {seed}\n" for path, word in parts.items()}
        self.chain.append(made)
        self.versions[made.name] = made
        return made

    def put_words(self, made):
        words = ["put", made.name]
        for part, data in (("programs", made.programs), ("panel", made.panel)):
            path = self.root / f"{part}-{made.name}.tar.gz"
            path.write_bytes(data)
            words += [path, hashlib.sha256(data).hexdigest()]
        return words

    def take_input(self, made):
        commits = [one.content for one in self.chain[:self.chain.index(made) + 1]][-2:]
        return pack(made.parts(*reversed(commits)).items())

    def there(self, *seeds, taken=False):
        """These versions are put or taken, one after the other."""
        for seed in seeds:
            made = self.version(seed)
            if taken:
                self.good("take", given=self.take_input(made))
            else:
                self.good(*self.put_words(made))

    def check_folders(self):
        """Each folder with the name of a commit is whole."""
        for path in self.at.iterdir():
            if COMMIT.fullmatch(path.name):
                files = [file for file in path.rglob("*") if file.is_file()]
                found = {file.relative_to(path).as_posix(): file.read_text() for file in files}
                self.assertEqual(found, self.versions[path.name].files)

    def stopped_put(self):
        """Two versions are there, and the put of a third one is stopped as soon as `now` leads to it.

        Gives back what was there before."""
        self.there("one", "two")
        kept, made = self.keep(), self.version("three")
        words, step = self.put_words(made), 0
        while self.now() != made.name:
            step += 1
            self.back_to(kept)
            self.assertEqual(self.steps(*words, number=step, when="after"), (-9, None))
        return kept
