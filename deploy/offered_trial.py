"""What the tests of deploy/offered.py share: an owner, an auditor and two repositories that sign, and an empty machine.

There is no test in here. Who has signed something is played: a file with signatures is a text that says it.
"""
import copy
import datetime
import hashlib
import io
import json
import os
from pathlib import Path
import tempfile
import unittest
from unittest import mock

from deploy import kept
from deploy import offered
from deploy import parcel
from deploy import signed
from deploy import version

NOON = datetime.datetime(2027, 1, 5, 12, tzinfo=datetime.timezone.utc)
HOUR, DAY = datetime.timedelta(hours=1), datetime.timedelta(days=1)
RUN = 53003353651
PROGRAMS, PANEL, AUDITOR = "owner/programs", "owner/panel", "auditor/yes"
RELEASE, YES = ".github/workflows/release.yml", ".github/workflows/yes.yml"
TRUST = {
    "form": 1, "number": 4, "epoch": 1, "until": "2028-01-01T00:00:00Z", "workflow": RELEASE,
    "parts": {"programs": {"repository": PROGRAMS, "id": 1001, "checks": ["build", "gates"]},
              "panel": {"repository": PANEL, "id": 1002, "checks": ["gates"]}},
    "auditor": {"repository": AUDITOR, "id": 2001, "workflow": YES},
    "begin": {"generation": 2, "number": 56, "newest": "2027-01-04T02:00:00Z"},
}


def sha256(data):
    return hashlib.sha256(data).hexdigest()


def text(moment):
    return moment.strftime("%Y-%m-%dT%H:%M:%SZ")


def changed(document, changes):
    """The bytes of a copy with other words. A change is a pair of a path, which is a tuple of names, and a word."""
    document = copy.deepcopy(document)
    for path, word in (changes or {}).items():
        place = document
        for name in path[:-1]:
            place = place[name]
        place[path[-1]] = word
    return json.dumps(document).encode()


def signature(data, repository=PROGRAMS, number=1001, workflow=RELEASE, commit="a" * 40, run=RUN, time=NOON - HOUR):
    """A file with signatures for these bytes. `number` is the one of the repository."""
    words = {"sha256": sha256(data), "repository": repository, "id": number, "workflow": workflow}
    return json.dumps(words | {"commit": commit, "run": run, "time": text(time)}).encode()


def the_trust(changes=None):
    data = changed(TRUST, changes)
    return {"trust.json": data, "trust.json.sig": f"the owner {sha256(data)}".encode()}


def the_version(number=57, seed="one", changes=None, **signed_by):
    """The five files of a version, the way that release.yml makes them."""
    files = {"programs.tar.gz": f"programs {seed}".encode(), "panel.tar.gz": f"panel {seed}".encode()}
    one = {"commit": "a" * 40, "tree": "1" * 40, "sha256": sha256(files["programs.tar.gz"])}
    other = {"commit": "b" * 40, "tree": "2" * 40, "sha256": sha256(files["panel.tar.gz"])}
    data = changed({
        "form": 1, "epoch": 1, "number": number, "made": text(NOON - 2 * HOUR), "until": text(NOON + 20 * DAY),
        "workflow": {"path": RELEASE, "commit": "a" * 40, "sha256": "e" * 64}, "machine": {"from": 3, "to": 4},
        "parts": {"programs": {"repository": PROGRAMS} | one, "panel": {"repository": PANEL} | other},
        "tested": {PROGRAMS: {"tree": "1" * 40, "checks": {"build": 1, "gates": 2}},
                   PANEL: {"tree": "2" * 40, "checks": {"gates": 3}}},
        "together": RUN,
    }, changes)
    names = {"version.json": data, "version.jsonl": signature(data, **signed_by)}
    return names | files | {"panel.jsonl": signature(files["panel.tar.gz"], PANEL, 1002, commit="b" * 40)}


def the_word(files, changes=None, time=NOON - HOUR, **signed_by):
    """The word of the auditor that this version is the newest one, made and signed at this time."""
    said = json.loads(files["version.json"])
    line = {"form": 1, "epoch": said["epoch"], "number": said["number"], "run": said["together"], "made": text(time)}
    data = changed(line | {"sha256": sha256(files["version.json"])}, changes)
    auditor = {"repository": AUDITOR, "number": 2001, "workflow": YES, "time": time}
    return {"newest.json": data, "newest.jsonl": signature(data, **(auditor | signed_by))}


class Signatures:
    """Says the same as signed.Signatures, but believes what stands in the file with the signatures."""

    def by_owner(self, data, path):
        if path.read_text() != f"the owner {sha256(data)}":
            raise signed.NotSigned("trust.json is not signed by the owner")

    def by_github(self, path, signatures, checksum, writer):
        said = json.loads(signatures.read_text())
        same = all(said[name] == writer[name] for name in ("repository", "id", "workflow"))
        if not same or said["sha256"] != checksum or sha256(path.read_bytes()) != checksum:
            raise signed.NotSigned(f"{path.name} is not signed by {writer['repository']}")
        return [signed.Signed(said["commit"], said["run"], datetime.datetime.fromisoformat(said["time"]))]


@unittest.skipUnless(os.geteuid() == 0, "these tests need root")
class Trial(unittest.TestCase):
    """A machine of the form 3 and of the generation 2, where nothing was before. Its clock says `self.clock`."""

    def setUp(self):
        folder = tempfile.TemporaryDirectory(prefix="offered-test-")
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)
        self.last, self.base, self.start = (self.root / name for name in ("last", "base", "start"))
        for path in (self.last, self.base, self.start):
            path.mkdir()
        self.set_generation(2)
        self.clock = NOON
        for name, does in (("time", lambda: self.clock.timestamp()), ("clock_gettime", lambda kind: 1000.0)):
            patch = mock.patch.object(kept.time, name, does)
            patch.start()
            self.addCleanup(patch.stop)
        self.memory = kept.Kept(self.last, self.base, self.start)
        self.offered = offered.Offered(self.memory, Signatures(), 3)

    def set_generation(self, number):
        (self.start / "generation").write_text(f"{number}\n")

    def set_counter(self, **words):
        self.memory.save_counter(self.memory.counter() | words)

    def parcel(self, files):
        """The bytes of one parcel with these files."""
        folder, stream = Path(tempfile.mkdtemp(dir=self.root)), io.BytesIO()
        for name, data in files.items():
            (folder / name).write_bytes(data)
        parcel.send(folder, next(iter(files)), stream)
        return stream.getvalue()

    def bring(self, files):
        """What the machine says to a parcel with these files."""
        return self.offered.take_in(io.BytesIO(self.parcel(files)))

    def begin(self, files=None):
        """The machine gets a trust.json, and the word about this version. The version itself is not here yet."""
        files = files or the_version()
        self.bring(the_trust())
        self.bring(the_word(files))
        return files

    def refused(self, sentence, does, *words):
        """It says this sentence, and nothing has changed on the disk."""
        before = self.state()
        with self.assertRaises((version.Wrong, signed.NotSigned)) as caught:
            does(*words)
        self.assertEqual(str(caught.exception), sentence)
        self.assertEqual(self.state(), before)

    def state(self):
        """Every file in both folders, with its content and with its number on the disk, so that a new one is seen."""
        return {str(path): (path.stat().st_ino, path.read_bytes() if path.is_file() else None)
                for folder in (self.last, self.base) for path in sorted(folder.rglob("*"))}
