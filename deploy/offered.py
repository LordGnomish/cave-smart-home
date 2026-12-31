"""What a messenger has brought: a trust.json, the word about the newest version, or a version. Nothing of it runs here.

take_in looks who has signed it, and keeps what is right. A version waits beside the others until the owner says yes. At
that moment ready asks everything about it once more. The messenger is never believed.
"""
import contextlib
import datetime
import hashlib
import os
import shutil
from pathlib import Path
from typing import NamedTuple

from deploy import kept
from deploy import parcel
from deploy import signed
from deploy import version

TEN_MINUTES = datetime.timedelta(minutes=10)
SIGNATURES = 1048576  # So large may a file with the signatures of GitHub be.

class Ready(NamedTuple):
    """What a yes needs: the later name of the folder, the version, the counter after it, and where it waits."""

    name: str
    version: dict
    counter: dict
    folder: Path

def _moment(text):
    return datetime.datetime.fromisoformat(text)

def _sha256(data):
    return hashlib.sha256(data).hexdigest()

def _fsync(path):
    descriptor = os.open(path, os.O_RDONLY | os.O_DIRECTORY)
    try:
        os.fsync(descriptor)
    finally:
        os.close(descriptor)

def _writer(trust, name):
    return trust["parts"][name] | {"workflow": trust["workflow"]}

class Offered:
    """`memory` is a kept.Kept, `signatures` a signed.Signatures, and `machine` the number of the form that this machine
    has."""

    def __init__(self, memory, signatures, machine):
        self.memory = memory
        self.signatures = signatures
        self.machine = machine
        self.place = memory.base / ".waiting"

    def take_in(self, stream, alone=contextlib.nullcontext):
        """One parcel. Others wait (`alone`) only when all of it is here, so a slow messenger holds up nobody."""
        folder = self.memory.base / f".incoming-{os.getpid()}"
        folder.mkdir()
        try:
            folder.chmod(0o755)  # The ordinary user who looks at the signatures reads in it.
            first = parcel.receive(stream, folder)
            with alone():
                if first == "trust.json":
                    return self._accept_trust(folder)
                if first == "newest.json":
                    return self._accept_newest(folder)
                return self._accept_version(folder)
        finally:
            shutil.rmtree(folder, ignore_errors=True)

    def trust(self):
        return self._read_trust(self.memory.last)[1]

    def waiting(self):
        try:
            data = kept.read_file(self.place / "version.json")
            return None if data is None else (version.read_version(data)["number"], _sha256(data))
        except version.Wrong:
            return None

    def ready(self, number, checksum):
        if self.waiting() is None:
            raise version.Wrong("no version waits for a yes")
        return self._checked(self.place, version.may_start, number, checksum)

    def may_go_back(self, name):
        data = kept.read_file(self.memory.base / name / "version.json")
        if data is None:  # It has come without a version.json, before this way was there.
            return
        old = version.read_version(data)
        trust = self.trust()
        counter = version.goes_on(self.memory.counter(), trust)
        version.may_go_back(old, trust, counter, self.memory.generation())
        self._machine(old)

    def _read_trust(self, folder):
        data = kept.read_file(folder / "trust.json")
        if data is None:
            raise version.Wrong("there is no trust.json here yet")
        self.signatures.by_owner(data, folder / "trust.json.sig")
        return data, version.read_trust(data)

    def _accept_trust(self, folder):
        data, trust = self._read_trust(folder)
        number = trust["number"]
        try:
            old_data, old = self._read_trust(self.memory.last)
        except (version.Wrong, signed.NotSigned):  # Then the new one takes its place.
            old_data, old = data, trust
        before = self.memory.counter()
        if number < old["number"] or (before is not None and number < before["trust"]):
            raise version.Wrong("trust.json is older than the one that was here")
        if number == old["number"] and data != old_data:
            raise version.Wrong("another trust.json with this number is here")
        if self.memory.now() > _moment(trust["until"]):
            raise version.Wrong("trust.json has ended")
        self._keep(folder, "trust.json.sig", "trust.json")
        self._remember(before, version.goes_on(before, trust) | {"trust": number})
        return f"trust.json number {number} counts here."

    def _read_word(self, folder, trust):
        path = folder / "newest.json"
        data = kept.read_file(path)
        if data is None:
            raise version.Wrong("there is no word about the newest version here yet")
        signatures = self.signatures.by_github(path, folder / "newest.jsonl", _sha256(data), trust["auditor"])
        newest = version.read_newest(data)
        if abs(signatures[0].time - _moment(newest["made"])) > TEN_MINUTES:
            raise version.Wrong("the word about the newest version was signed at another time than it says")
        return newest

    def _accept_newest(self, folder):
        trust = self.trust()
        newest = self._read_word(folder, trust)
        made = _moment(newest["made"])
        if made - self.memory.now() > TEN_MINUTES:
            raise version.Wrong("the clock is earlier than a signed word")
        before = self.memory.counter()
        counter = version.goes_on(before, trust)
        if made < _moment(counter["newest"]):
            raise version.Wrong("the word about the newest version is older than one that was here")
        self._keep(folder, "newest.jsonl", "newest.json")
        self._remember(before, counter | {"newest": newest["made"]})
        number = newest["number"]
        was_here = (newest["epoch"], number) <= (counter["epoch"], counter["number"])
        if was_here or self.waiting() == (number, newest["sha256"]):
            return f"Version {number} is known here."
        return f"Version {number} is not here yet."

    def _keep(self, folder, *names):
        """The signature goes first. After a stop in between the two do not fit, and the next parcel puts that right."""
        for name in names:
            data = kept.read_file(folder / name, SIGNATURES)
            try:
                old = kept.read_file(self.memory.last / name, SIGNATURES)
            except version.Wrong:
                old = None
            if old != data:
                kept.write_file(self.memory.last / name, data)

    def _remember(self, before, counter):
        if counter != before:
            self.memory.save_counter(counter)

    def _machine(self, offered):
        if not offered["machine"]["from"] <= self.machine <= offered["machine"]["to"]:
            raise version.Wrong("this version needs another machine")

    def _read_offered(self, folder, trust):
        """Who has made this version, and whether everything that lies beside its list belongs to it."""
        path = folder / "version.json"
        data = kept.read_file(path)
        checksum = _sha256(data)
        signatures = self.signatures.by_github(path, folder / "version.jsonl", checksum, _writer(trust, "programs"))
        offered = version.read_version(data)
        programs, panel = offered["parts"]["programs"], offered["parts"]["panel"]
        commit = programs["commit"]
        fits = any(one.run == offered["together"] and one.commit == commit for one in signatures)
        if not fits or commit != offered["workflow"]["commit"]:
            raise version.Wrong("version.json names another run or another commit than its signature")
        for name, part in (("programs.tar.gz", programs), ("panel.tar.gz", panel)):
            with (folder / name).open("rb") as source:
                if hashlib.file_digest(source, "sha256").hexdigest() != part["sha256"]:
                    raise version.Wrong(f"{name} is not the one of this version")
        signatures = self.signatures.by_github(
            folder / "panel.tar.gz", folder / "panel.jsonl", panel["sha256"], _writer(trust, "panel"))
        if not any(one.commit == panel["commit"] for one in signatures):
            raise version.Wrong("panel.tar.gz was built out of another commit than version.json says")
        return checksum, offered

    def _checked(self, folder, may, *yes):
        """Everything that has to be true for the version in this folder. `may` is a function of version.py."""
        trust = self.trust()
        newest = self._read_word(self.memory.last, trust)
        checksum, offered = self._read_offered(folder, trust)
        self._machine(offered)
        counter = version.goes_on(self.memory.counter(), trust)
        may(*yes, offered, checksum, newest, trust, counter, self.memory.generation(), self.memory.now())
        return Ready(checksum[:40], offered, version.taken(offered, newest, trust, counter), folder)

    def _accept_version(self, folder):
        ready = self._checked(folder, version.may_offer)
        staging = self.memory.base / f".staging-{os.getpid()}"
        _fsync(folder)
        try:
            if os.path.lexists(self.place):
                self.place.rename(staging)
            folder.rename(self.place)
            _fsync(self.memory.base)
        finally:
            shutil.rmtree(staging, ignore_errors=True)
        return f"Version {ready.version['number']} waits for a yes."
