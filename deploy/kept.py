"""What the machine remembers between two commands: the counter on two disks, the generation, and the time.

A file is on its disk together with its folder before anything goes on. A stop at any step leaves the old one or the new
one, and never a half one.
"""
import json
import os
import re
import stat
import time
from datetime import datetime
from datetime import timezone

from deploy import version

def _open(path, flags):
    return os.open(path, flags | os.O_NONBLOCK | os.O_NOFOLLOW)

def _only_root_writes(info):
    return info.st_uid == 0 and not info.st_mode & 0o022

def read_file(path, most=65536):
    """The bytes of an ordinary file with one name that only root can write, or None when nothing is there."""
    wrong = version.Wrong(f"{path} cannot be believed")
    try:
        with open(path, "rb", opener=_open) as source:
            info = os.fstat(source.fileno())
            if not stat.S_ISREG(info.st_mode) or info.st_nlink != 1 or not _only_root_writes(info):
                raise wrong
            data = source.read(most + 1)
    except FileNotFoundError:
        return None
    except OSError as error:
        raise wrong from error
    if len(data) > most:
        raise wrong
    return data

def write_file(path, data):
    """Everybody may read it. The name in between is always the same, so nothing of a stopped command stays for ever."""
    temporary = path.with_name(f".{path.name}.new")
    descriptor = os.open(temporary, os.O_WRONLY | os.O_CREAT | os.O_TRUNC | os.O_NOFOLLOW, 0o644)
    with os.fdopen(descriptor, "wb") as target:
        os.fchmod(descriptor, 0o644)
        target.write(data)
        target.flush()
        os.fsync(descriptor)
    os.replace(temporary, path)
    descriptor = os.open(path.parent, os.O_RDONLY | os.O_DIRECTORY)
    try:
        os.fsync(descriptor)
    finally:
        os.close(descriptor)

def _check_folder(folder):
    wrong = version.Wrong(f"{folder} has to be a folder of root, and nobody else may write into it")
    try:
        info = os.lstat(folder)
    except OSError as error:
        raise wrong from error
    if not stat.S_ISDIR(info.st_mode) or not _only_root_writes(info):
        raise wrong

class Kept:
    """`last` is the folder on the second disk, `base` the one with the versions. `run` is empty after each start."""

    def __init__(self, last, base, run):
        self.last = last
        self.base = base
        self.run = run

    def place(self, folder):
        _check_folder(folder)
        data = read_file(folder / "counter.json")
        return None if data is None else version.read_counter(data)

    def counter(self):
        """What both places say together. One that cannot be read does not count, but then the other one has to."""
        values = []
        failed = False
        for folder in (self.last, self.base):
            try:
                values.append(self.place(folder))
            except version.Wrong:
                values.append(None)
                failed = True
        if failed and values == [None, None]:
            raise version.Wrong("the counter cannot be read in any of its two places")
        return version.both(*values)

    def save_counter(self, counter):
        for folder in (self.last, self.base):
            _check_folder(folder)
        data = version.write_counter(counter)
        write_file(self.last / "counter.json", data)
        write_file(self.base / "counter.json", data)

    def generation(self):
        """The number that came from outside at the last start of the machine, or None."""
        try:
            data = read_file(self.run / "generation")
        except version.Wrong:
            return None
        if data is None or re.fullmatch(rb"[1-9][0-9]{0,15}\n?", data) is None:
            return None
        number = int(data)
        return number if number <= 9007199254740991 else None

    def _counted(self, running):
        """The time that the machine has counted by itself, or None when it does not know it."""
        try:
            saved = json.loads(read_file(self.run / "clock.json") or b"null")
            clock, before = saved["clock"], saved["running"]
            if any(type(number) not in (int, float) for number in (clock, before)):
                return None
            counted = clock + running - before
            datetime.fromtimestamp(counted, timezone.utc)  # A number that is no time raises an error here.
        except (version.Wrong, KeyError, OSError, OverflowError, RecursionError, TypeError, ValueError):
            return None
        return counted

    def now(self, keep=True):
        """The time of the clock, or the one that the machine has counted by itself when that is later."""
        clock = time.time()
        running = time.clock_gettime(time.CLOCK_BOOTTIME)
        clock = max(clock, self._counted(running) or clock)
        if keep:
            self.run.mkdir(parents=True, exist_ok=True)
            write_file(self.run / "clock.json", json.dumps({"clock": clock, "running": running}).encode())
        return datetime.fromtimestamp(clock, timezone.utc)
