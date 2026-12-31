#!/usr/bin/env python3
"""Atomically install and switch house releases; run as root.

put verifies both archives before extraction, activates NAME, and looks whether it is well: both services were started,
the house answers within 15 seconds, what runs three seconds later is this version, and the house still answers then.
The reader has to run too when /etc/house/settings.json names its user (491). Otherwise it goes back.
offer reads what a messenger brings and keeps it when the right ones have signed it (offered.py). It runs nothing of it.
yes NUMBER CHECKSUM asks everything about the version that waits once more, and then it is a put. Its number is on both
disks before anything is switched, so it never comes a second time, also when it goes back or the power goes off.
back exchanges now and before; a second back therefore moves forward again. shows prints the state.
wanted UNIT ends with 0 when the settings of the house name this service, and with 1 when they do not.
A command leaves the note .undo until it has seen how it ends. While the note is there, the next one first goes back to
what was there before, and goes on only when that is well. settle does the first half of it at the start of the machine,
before the programs (house-settle.service), and waits for a command at work. shows changes nothing then.
For a trial --at names another folder than /opt/house, --port another port of the house than 8080, --systemctl
another program than systemctl, --settings another file than /etc/house/settings.json, --proc and --groups other folders
than /proc and /sys/fs/cgroup, and --no-units leaves the services out. The house is asked at 127.0.0.1 and nowhere else.
--start, --gh, --roots, --owner-keys and --looks do the same for what offer and yes need.

Examples:
  python3 deploy/house_release.py put NAME programs.tar.gz SHA256 panel.tar.gz SHA256
  python3 deploy/house_release.py back
  python3 deploy/house_release.py shows
"""
import argparse
import contextlib
import fcntl
import filecmp
import hashlib
import http.client
import json
import os
from pathlib import Path
import re
import shutil
import signal
import sys
import stat
import tarfile
import time

# Only security/run_program.py may start a program.
sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from deploy import kept, offered, signed, version
from security.run_program import ProgramError, run_program

VERSION = re.compile(r"[0-9a-f]{40}")
DIGEST = re.compile(r"[0-9a-fA-F]{64}")
PROGRAMS = {"house", "hue-reader"}
READER_USER = 491  # The number of hue-reader in deploy/house.sysusers.
LIMIT = 200 * 1024 * 1024
SUM = re.compile(r"[0-9a-f]{64}")
MACHINE = 1  # The form of this machine: its units, users and folders. It grows when a version can notice a change.
RELEASE_ERROR = "release.json is not the one of this commit"
MISSING = "the list of the commits that were here is missing, and the owner has to say which one was the last"
AFTER = "this commit does not come after the last one that was here"
INPUT_ERROR = "the input is not the expected tar file"

class Problem(Exception):
    pass

def sync_dir(path):
    fd = os.open(path, os.O_RDONLY | os.O_DIRECTORY)
    try:
        os.fsync(fd)
    finally:
        os.close(fd)

def selected(base, link):
    try:
        name = os.readlink(base / link)
    except FileNotFoundError:
        return None
    if not VERSION.fullmatch(name):
        raise Problem(f"{link} does not name a release")
    return name

def set_link(base, link, name):
    if name is None:
        (base / link).unlink(missing_ok=True)
        sync_dir(base)
        return
    temporary = base / f".switch-{os.getpid()}"
    temporary.unlink(missing_ok=True)
    os.symlink(name, temporary)
    os.replace(temporary, base / link)
    sync_dir(base)

def write_undo(base, command, current, previous, target, made):
    note = {"command": command, "now": current, "before": previous, "to": target, "made": made}
    temporary = base / f".switch-{os.getpid()}"
    with temporary.open("w", encoding="utf-8") as output:
        json.dump(note, output)
        output.flush()
        os.fsync(output.fileno())
    os.replace(temporary, base / ".undo")
    sync_dir(base)
    return note

def lock_file(base, name):
    fd = os.open(base / name, os.O_RDWR | os.O_CREAT | os.O_NOFOLLOW, 0o600)
    return os.fdopen(fd, "rb+")

def lock_now(lock):
    """False when somebody else has it."""
    try:
        fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
    except BlockingIOError:
        return False
    return True

def wait_for(base, lock):
    """Only settle waits for the command at work. False when that command asks for this very start, and waits for it."""
    end = time.monotonic() + 15 * 60
    while time.monotonic() < end:
        if lock_now(lock):
            return True
        with lock_file(base, ".release.start") as start:
            if not lock_now(start):
                return False
        time.sleep(0.2)
    raise Problem("another command of this program has been at work for 15 minutes")

def take_finished(last, note):
    if note["command"] != "take":
        return False
    history = read_taken(last)
    return bool(history) and history[-1] == note["to"]

def need(is_so):
    if not is_so:
        raise ValueError

def check_form(note):
    need(isinstance(note, dict) and set(note) == {"command", "now", "before", "to", "made"})
    now, before, to, made = note["now"], note["before"], note["to"], note["made"]
    need(note["command"] in ("put", "take", "back", "yes") and type(made) is bool and to is not None)
    need(all(isinstance(name, str) and VERSION.fullmatch(name) for name in (now, before, to) if name is not None))
    need(now != before if now else before is None)
    need(not made or to not in (now, before))
    need(note["command"] != "back" or (now is not None and to == before))

def is_folder(path):
    return path.is_dir() and not path.is_symlink()

def check_place(base, last, note):
    """Every state that a command or a way back can leave is right, and nothing else."""
    now, before, to = note["now"], note["before"], note["to"]
    need(all(is_folder(base / name) for name in (now, before) if name))
    there = os.path.lexists(base / to)
    need(is_folder(base / to) if there else note["made"])
    runs = selected(base, "now")
    need(runs in (now, to) and selected(base, "before") in (before, now))
    need(runs != to or there)
    need(runs == to or not take_finished(last, note))

def read_undo(base, last):
    path = base / ".undo"
    if not os.path.lexists(path):
        return None
    try:
        need(stat.S_ISREG(path.lstat().st_mode))
        note = json.loads(path.read_text(encoding="utf-8"), object_pairs_hook=unique)
        check_form(note)
        check_place(base, last, note)
        return note
    except (Problem, OSError, ValueError):
        raise Problem(".undo does not fit what lies here") from None

def end_command(base):
    (base / ".undo").unlink(missing_ok=True)
    sync_dir(base)

def remove_version(base, path):
    if not os.path.lexists(path):
        return
    staging = base / f".staging-{os.getpid()}"
    path.rename(staging)
    sync_dir(base)
    shutil.rmtree(staging)
    sync_dir(base)

def chosen(base):
    """The versions of now and before. Both have to be here, because the way back needs them."""
    names = [selected(base, link) for link in ("now", "before")]
    if any(name and not is_folder(base / name) for name in names):
        raise Problem("now or before leads to a version that is not here; nothing is changed")
    return names

def switch(base, target, current):
    if current and current != target:
        set_link(base, "before", current)
    set_link(base, "now", target)
def checked_archive(archive, expected, copy):
    if not DIGEST.fullmatch(expected):
        raise Problem(f"bad checksum argument: {archive}")
    digest, total = hashlib.sha256(), 0
    fd = os.open(archive, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK)
    with os.fdopen(fd, "rb") as source, copy.open("xb") as target:
        info = os.fstat(source.fileno())
        if not stat.S_ISREG(info.st_mode) or info.st_size > LIMIT:
            raise Problem(f"bad archive size or type: {archive}")
        for block in iter(lambda: source.read(1024 * 1024), b""):
            total += len(block)
            if total > LIMIT:
                raise Problem(f"archive exceeds 200 MiB: {archive}")
            digest.update(block)
            target.write(block)
    if digest.hexdigest() != expected.lower():
        raise Problem(f"checksum mismatch: {archive}; nothing was extracted from it")

def unpack(archive, target, programs):
    seen = set()
    total = 0
    with tarfile.open(archive, "r:gz") as tar:
        for member in tar:
            parts = [part for part in member.name.split("/") if part not in ("", ".")]
            if member.name.startswith("/") or ".." in parts or member.issym() or member.islnk():
                raise Problem("unsafe archive member")
            name = "/".join(parts)
            if not name and member.isdir():
                continue
            ordinary = member.isfile() or member.isdir()
            valid = name in PROGRAMS and member.isfile() if programs else bool(name) and ordinary
            if not valid or name in seen:
                raise Problem("unexpected or duplicate archive member")
            seen.add(name)
            path = target.joinpath(*parts)
            if member.isdir():
                path.mkdir(parents=True, exist_ok=True)
                continue
            total += member.size
            if member.size < 0 or total > LIMIT:
                raise Problem(f"expanded archive exceeds 200 MiB: {archive}")
            path.parent.mkdir(parents=True, exist_ok=True)
            source = tar.extractfile(member)
            if source is None:
                raise Problem("unreadable archive member")
            place = os.open(path, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o755 if programs else 0o644)
            with source, os.fdopen(place, "wb") as output:
                left = member.size
                while left:
                    block = source.read(min(1024 * 1024, left))
                    if not block:
                        raise Problem("short archive member")
                    output.write(block)
                    left -= len(block)
                output.flush()
                os.fsync(output.fileno())
    if programs and seen != PROGRAMS:
        raise Problem("the programs archive must contain exactly house and hue-reader")
def sync_folders(top):
    for here, _, _ in os.walk(top, topdown=False):
        sync_dir(here)
def layout(root):
    result = {}
    for here, folders, files in os.walk(root):
        for name in folders + files:
            path = Path(here, name)
            kind = "d" if path.is_dir() and not path.is_symlink() else "f" if path.is_file() else None
            if kind is None or path.is_symlink():
                raise Problem(f"non-ordinary file in installed version: {path}")
            result[str(path.relative_to(root))] = kind
    return result
def same_tree(stage, installed):
    left, right = layout(stage), layout(installed)
    return left == right and all(
        kind == "d" or filecmp.cmp(stage / name, installed / name, shallow=False)
        for name, kind in left.items()
    )
def versions(base):
    found = [p for p in base.iterdir() if VERSION.fullmatch(p.name) and p.is_dir() and not p.is_symlink()]
    return sorted(found, key=lambda p: p.stat().st_mtime_ns, reverse=True)
def cleanup(base, offering=False):
    """What stopped commands have left. A parcel that is just arriving is none of it, and then somebody has the lock for
    parcels. `offering` says that this very command has it."""
    changed = False
    with lock_file(base, ".offer.lock") as parcel:
        mine = (".staging-", ".switch-", ".incoming-") if offering or lock_now(parcel) else (".staging-", ".switch-")
        for path in base.iterdir():
            if path.name.startswith(mine):
                shutil.rmtree(path) if path.is_dir() and not path.is_symlink() else path.unlink()
                changed = True
    if changed:
        sync_dir(base)
def prune(base, note):
    running, before = selected(base, "now"), selected(base, "before")
    keep = {p.name for p in versions(base)[:3]} | {running, before}
    keep.update(note[key] for key in ("now", "before", "to") if note[key])
    for path in versions(base):
        if path.name not in keep:
            remove_version(base, path)
def read_settings(path):
    """The services that have to run, and the checksum of the settings. The settings of the house say it: the reader is
    one of them when its user stands there. So only root can take it away, and no folder that is gone and no process
    that has ended."""
    try:
        with open(os.open(path, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK), "rb") as file:
            found = os.fstat(file.fileno())
            need(stat.S_ISREG(found.st_mode) and found.st_uid == 0 and not found.st_mode & 0o022)
            data = file.read()
        settings = json.loads(data.decode("utf-8"), object_pairs_hook=unique)
        need(isinstance(settings, dict))
        readers = settings.get("readers")
        need(readers is None and "readers" not in settings or isinstance(readers, list) and 1 <= len(readers) <= 16)
        users = []
        for reader in readers or []:
            need(isinstance(reader, dict) and set(reader) == {"user", "things"} and type(reader["user"]) is int)
            need(isinstance(reader["things"], list) and all(isinstance(thing, str) for thing in reader["things"]))
            need(reader["user"] not in users)
            users.append(reader["user"])
    except (OSError, ValueError, Problem):
        raise Problem("the settings of the house are not right, and they say which services have to run") from None
    return Services.units if READER_USER in users else Services.units[:1], hashlib.sha256(data).hexdigest()
class Services:
    """The services of the house, and which version each of them runs. `wanted` are the ones that have to run."""

    units = ("house.service", "hue-reader.service")

    def __init__(self, base, systemctl, proc, groups, settings):
        self.base = base
        self.systemctl = systemctl
        self.proc = proc
        self.groups = groups
        self.settings = settings
        self.wanted, self.checksum = read_settings(settings) if systemctl else (self.units, None)

    def same_settings(self):
        """The programs have read the settings at their start, and this command at its beginning. When they are not the
        same any more, nobody knows what was looked at. A change after this moment has nothing to do with the command.
        """
        if read_settings(self.settings)[1] != self.checksum:
            raise Problem("the settings have changed while this command was at work, so the note stays; do it again")

    def version(self, unit, number):
        """The version of the program that this process runs. None when the process is gone."""
        try:
            program = Path(os.readlink(self.proc / str(number) / "exe"))
        except (FileNotFoundError, ProcessLookupError):
            return None
        ours = program.parent.parent == Path(os.path.realpath(self.base)) and program.name == unit.split(".")[0]
        return program.parent.name if ours else "another"

    def look(self):
        """One look at both services: what systemd says about each, and what the kernel still has of it."""
        words = ("Id", "ActiveState", "MainPID", "ControlPID", "ControlGroup")
        command = [self.systemctl, "show", f"--property={','.join(words)}", *self.units]
        try:
            need((self.groups / "cgroup.controllers").is_file())  # Without them a group that is gone says nothing.
            said = run_program(command, timeout=60, text=True, capture_output=True, check=True).stdout
            blocks = [dict(line.split("=", 1) for line in block.splitlines()) for block in said.strip().split("\n\n")]
            found = {block["Id"]: block for block in blocks}
            return {unit: self.read(unit, *(found[unit][word] for word in words[1:])) for unit in self.units}
        except (OSError, ProgramError, KeyError, ValueError):
            raise Problem("systemctl does not say what runs") from None

    def read(self, unit, state, main, control, group):
        """`process` is the main process of an active service, with its version. `over` says that a service has ended,
        and that nothing of it is left."""
        number, control = int(main), int(control)
        version = self.version(unit, number) if number and state == "active" else None
        left = any(self.holds(path) for path in {group, f"/system.slice/{unit}"} - {""})
        return {
            "process": (number, version) if version else None,
            "over": state in ("inactive", "failed") and not number and not control and not left,
        }

    def holds(self, group):
        """Whether the kernel has a process in this group, or below it. Only a group whose folder is gone has none for
        sure. One that is there has to say it."""
        folder = self.groups / group.lstrip("/")
        try:
            said = dict(line.split(" ", 1) for line in (folder / "cgroup.events").read_text().splitlines())
        except FileNotFoundError:
            need(not os.path.lexists(folder))
            return False
        need(said.get("populated") in ("0", "1"))
        return said["populated"] == "1"

    def what_is_wrong(self, name):
        """The first thing that is not as it has to be, or None. A service that is wanted goes on running: three seconds
        later it is still the same process, of this version. One that is not wanted is over."""
        first = self.look()
        time.sleep(3)
        now = self.look()
        for unit in self.wanted:
            process = now[unit]["process"]
            if process is None or process != first[unit]["process"]:
                return f"{unit} does not run"
            if process[1] != name:
                return f"{unit} runs another version"
        for unit in self.units:
            if unit not in self.wanted and not now[unit]["over"]:
                return f"{unit} is not wanted, and something of it still runs"
        return None

    def restart(self):
        """The second lock says that this command itself asks for the start. So settle lets it through (wait_for)."""
        if self.systemctl is None:
            return True
        others = [unit for unit in self.units if unit not in self.wanted]
        with lock_file(self.base, ".release.start") as start:
            fcntl.flock(start, fcntl.LOCK_EX)
            try:
                run_program([self.systemctl, "reset-failed", *self.units], timeout=60, capture_output=True)
                if others:  # Whether they are over is looked at afterwards.
                    run_program([self.systemctl, "stop", *others], timeout=120)
                run_program([self.systemctl, "restart", *self.wanted], timeout=120, check=True)
                return True
            except (OSError, ProgramError):
                return False

    def stop(self):
        """True when both are over and have left nothing behind."""
        if self.systemctl is None:
            return True
        for action, timeout in (("stop", 120), ("reset-failed", 60)):
            with contextlib.suppress(OSError, ProgramError):
                run_program([self.systemctl, action, *self.units], timeout=timeout, capture_output=True)
        return all(service["over"] for service in self.look().values())
def answers(port, timeout):
    """One question to the house."""
    with contextlib.closing(http.client.HTTPConnection("127.0.0.1", port, timeout=timeout)) as connection:
        with contextlib.suppress(OSError, http.client.HTTPException):
            connection.request("GET", "/api/home/v2/names")
            return connection.getresponse().status in (401, 503)
    return False
def alive(port):
    deadline = time.monotonic() + 15
    while time.monotonic() < deadline:
        if answers(port, 1):
            return True
        time.sleep(0.2)
    return False
def unwell(services, port, name):
    """Starts both services anew, and says why this version is not well. The last thing it looks at is the answer."""
    if not services.restart():
        return "the programs cannot be started"
    if not alive(port):
        return "the house does not answer"
    if services.systemctl is None:
        return None
    wrong = services.what_is_wrong(name) or (None if answers(port, 5) else "the house does not answer any more")
    if wrong is None:
        services.same_settings()
    return wrong
def git_id(kind, body):
    return hashlib.sha1(kind + b" " + str(len(body)).encode() + b"\0" + body, usedforsecurity=False).hexdigest()
def tree_entry(data, wanted):
    at, found = 0, None
    while at < len(data):
        space, zero = data.find(b" ", at), data.find(b"\0", at)
        if space < 0 or zero < space or zero + 21 > len(data):
            raise Problem(RELEASE_ERROR)
        mode, name = data[at:space], data[space + 1:zero]
        if not re.fullmatch(b"[0-7]+", mode) or not name or b"/" in name:
            raise Problem(RELEASE_ERROR)
        if name == wanted:
            if found is not None:
                raise Problem(RELEASE_ERROR)
            found = mode, data[zero + 1:zero + 21]
        at = zero + 21
    return found
def unique(pairs):
    if len(pairs) != len(dict(pairs)):
        raise ValueError("duplicate field")
    return dict(pairs)
def read_take(folder):
    data = (folder / "commits").read_bytes()
    commits, at = [], 0
    while at < len(data):
        zero = data.find(b"\0", at)
        if zero < 0 or not re.fullmatch(rb"commit [0-9]+", data[at:zero]):
            raise Problem("commits does not contain git commit objects")
        start, end = zero + 1, zero + 1 + int(data[at + 7:zero])
        if end > len(data):
            raise Problem("commits does not contain git commit objects")
        body = data[start:end]
        commits.append((git_id(b"commit", body), body))
        at = end
    if not commits:
        raise Problem("commits does not contain git commit objects")
    trees = [(folder / f"tree-{n}").read_bytes() for n in (1, 2, 3)]
    numbers = [git_id(b"tree", tree) for tree in trees]
    release = (folder / "release.json").read_bytes()
    expected = (
        (b"services", b"40000", numbers[1]),
        (b"house", b"40000", numbers[2]),
        (b"release.json", b"100644", git_id(b"blob", release)),
    )
    if commits[0][1].split(b"\n", 1)[0] != f"tree {numbers[0]}".encode():
        raise Problem(RELEASE_ERROR)
    for tree, (name, mode, number) in zip(trees, expected, strict=True):
        if tree_entry(tree, name) != (mode, bytes.fromhex(number)):
            raise Problem(RELEASE_ERROR)
    try:
        document = json.loads(release.decode(), object_pairs_hook=unique)
        if set(document) != {"programs", "panel"}:
            raise ValueError
        for key in ("programs", "panel"):
            item = document[key]
            if set(item) != {"commit", "sha256"}:
                raise ValueError
            if not isinstance(item["commit"], str) or not VERSION.fullmatch(item["commit"]):
                raise ValueError
            if not isinstance(item["sha256"], str) or not SUM.fullmatch(item["sha256"]):
                raise ValueError
    except (AttributeError, KeyError, TypeError, ValueError, UnicodeError) as error:
        raise Problem("release.json does not have the expected form") from error
    return commits, [document[key]["sha256"] for key in ("programs", "panel")]
def receive(folder):
    names = "commits tree-1 tree-2 tree-3 release.json programs.tar.gz panel.tar.gz".split()
    limits = [4 * 1024 * 1024] * 4 + [4096, LIMIT, LIMIT]
    seen = 0
    with tarfile.open(fileobj=sys.stdin.buffer, mode="r|") as tar:
        for member in tar:
            if seen == len(names) or member.name != names[seen] or not member.isfile():
                raise Problem(INPUT_ERROR)
            if member.size < 0 or member.size > limits[seen]:
                raise Problem(INPUT_ERROR)
            source = tar.extractfile(member)
            with source, (folder / names[seen]).open("xb") as output:
                shutil.copyfileobj(source, output, 1024 * 1024)
            seen += 1
    if seen != len(names):
        raise Problem(INPUT_ERROR)
def check_last_folder(folder):
    try:
        info = os.lstat(folder)
    except OSError:
        raise Problem("the folder of the list has to belong to root, and nobody else may write into it") from None
    if not stat.S_ISDIR(info.st_mode) or info.st_uid != 0 or info.st_mode & 0o022:
        raise Problem("the folder of the list has to belong to root, and nobody else may write into it")
def read_taken(folder):
    try:
        fd = os.open(folder / "taken", os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK)
        with os.fdopen(fd, "rb") as source:
            info = os.fstat(source.fileno())
            if not stat.S_ISREG(info.st_mode) or info.st_uid or info.st_nlink != 1 or info.st_mode & 0o022:
                return None
            lines = source.read().decode("ascii").splitlines()
        if not lines or any(not VERSION.fullmatch(line) for line in lines) or len(lines) != len(set(lines)):
            return None
        return lines
    except (OSError, UnicodeError):
        return None
def save_taken(folder, lines):
    temporary = folder / ".taken-new"  # Always this name, so the next command writes over what a stopped one has left.
    place = os.open(temporary, os.O_WRONLY | os.O_CREAT | os.O_TRUNC | os.O_NOFOLLOW, 0o600)
    with os.fdopen(place, "w", encoding="ascii") as output:
        output.write("".join(f"{line}\n" for line in lines))
        output.flush()
        os.fsync(output.fileno())
    os.replace(temporary, folder / "taken")
    sync_dir(folder)
def check_chain(commits, history):
    ids = [number for number, _ in commits]
    if ids[0] in history or ids[-1] != history[-1] or ids.count(history[-1]) != 1:
        raise Problem(AFTER)
    for (_, body), (parent, _) in zip(commits, commits[1:], strict=False):
        head = body.split(b"\n\n", 1)[0]
        line = next((line for line in head.split(b"\n") if line.startswith(b"parent ")), b"")
        if line != b"parent " + parent.encode():
            raise Problem(AFTER)
def put_back(base, last, note):
    """Selects what was selected before that command. True when it had come to its end after all."""
    finished = take_finished(last, note)
    if finished or note["now"] is None:  # This word is only about the very first version.
        (base / ".first-take").unlink(missing_ok=True)
    if not finished:
        set_link(base, "before", note["before"])
        set_link(base, "now", note["now"])
    return finished

def take_away(base, note):
    """The version that the command has brought, when it was not there before."""
    if note["made"]:
        remove_version(base, base / note["to"])

def settle(base, last, note):
    """At the start of the machine, before the programs. The note stays until a command has heard from the house."""
    if put_back(base, last, note):
        end_command(base)
        return
    take_away(base, note)
    print(f"The last command did not come to a good end, so {note['now'] or 'no version'} is selected again.")

def recover(base, last, port, services, note, although_silent):
    """Before every command that changes something. It goes on only when the version of before is well."""
    old = note["now"]
    if old is None and not take_finished(last, note) and not services.stop():
        raise Problem("the last command did not come to a good end, and its programs cannot be stopped")
    if put_back(base, last, note):
        end_command(base)
        return
    why = unwell(services, port, old) if old else None
    if why and not although_silent:
        raise Problem(f"the last command did not come to a good end, {old} is selected again, "
                      f"and it gives no sign of life ({why})")
    if why:  # The note stays until the one of the new command takes its place.
        print(f"{old} gives no sign of life ({why}), and the command goes on all the same.")
        return
    take_away(base, note)
    print(f"The last command did not come to a good end, so {old or 'no version'} is selected again.")
    end_command(base)

def take(base, last, port, services):
    check_last_folder(last)
    folder = base / f".incoming-{os.getpid()}"
    folder.mkdir(mode=0o700)
    try:
        def too_late(signum, frame):
            raise Problem("what arrives has taken longer than ten minutes")
        previous_handler = signal.signal(signal.SIGALRM, too_late)
        signal.alarm(600)
        try:
            receive(folder)
        finally:
            signal.alarm(0)
            signal.signal(signal.SIGALRM, previous_handler)
        commits, sums = read_take(folder)
        name, current = commits[0][0], selected(base, "now")
        history = read_taken(last)
        if history is None:
            if current is not None or os.path.lexists(last / "taken"):
                raise Problem(MISSING)
            if len(commits) != 1:
                raise Problem(AFTER)
        else:
            check_chain(commits, history)
        code, seen = put(base, port, services, [
            name, str(folder / "programs.tar.gz"), sums[0], str(folder / "panel.tar.gz"), sums[1],
        ], command="take")
        pending = base / ".first-take"
        if current is None and selected(base, "now") == name:
            pending.write_text(name, encoding="ascii")
        if code == 0:
            save_taken(last, (history or []) + [name])
            pending.unlink(missing_ok=True)
        return code, seen
    finally:
        shutil.rmtree(folder, ignore_errors=True)
def last_was(folder, name):
    check_last_folder(folder)
    if not VERSION.fullmatch(name):
        raise Problem("COMMIT must be exactly 40 lowercase hexadecimal characters")
    print(f"This replaces taken with the single line {name}; enter yes to confirm.")
    if sys.stdin.readline().strip() != "yes":
        raise Problem("last-was was not confirmed; taken is unchanged")
    save_taken(folder, [name])
    print("The one last commit that was here is now recorded.")
def offer(base, arriving):
    """One parcel at a time, with a lock of its own. The others have to wait only while it is judged."""
    with lock_file(base, ".offer.lock") as offer_lock:
        if not lock_now(offer_lock):
            raise Problem("another parcel is just arriving")

        @contextlib.contextmanager
        def alone():
            with lock_file(base, ".release.lock") as lock:
                if not lock_now(lock):
                    raise Problem("another command of this program is at work")
                yield

        with alone():
            cleanup(base, offering=True)
        print(arriving.take_in(sys.stdin.buffer, alone))
    return 0

def put(base, port, services, words, command="put", confirmed=(None, None)):
    """Gives back how it ends, and whether that was seen. Otherwise the note stays. `confirmed` is for a yes: what the
    machine remembers, and what waits."""
    memory, ready = confirmed
    name, programs, programs_sum, panel, panel_sum = words
    if not VERSION.fullmatch(name):
        raise Problem("NAME must be exactly 40 lowercase hexadecimal characters")
    current, previous = chosen(base)
    installed, stage, created = base / name, None, False
    try:
        stage = base / f".staging-{os.getpid()}"
        stage.mkdir()
        programs_copy, panel_copy = stage / ".programs.tar.gz", stage / ".panel.tar.gz"
        checked_archive(programs, programs_sum, programs_copy)
        checked_archive(panel, panel_sum, panel_copy)
        (stage / "panel").mkdir()
        unpack(programs_copy, stage, True)
        unpack(panel_copy, stage / "panel", False)
        if ready:
            kept.write_file(stage / "version.json", kept.read_file(ready.folder / "version.json"))
        programs_copy.unlink()
        panel_copy.unlink()
        sync_folders(stage)
        if os.path.lexists(installed):
            if not installed.is_dir() or installed.is_symlink() or not same_tree(stage, installed):
                raise Problem(f"{name} already exists with different bytes; now is unchanged")
            shutil.rmtree(stage)
            stage = None
        else:
            note = write_undo(base, command, current, previous, name, True)
            stage.rename(installed)
            stage = None
            created = True
            sync_dir(base)
    finally:
        if stage is not None:
            shutil.rmtree(stage, ignore_errors=True)
    if not created:
        note = write_undo(base, command, current, previous, name, False)
    if ready:
        memory.save_counter(ready.counter)  # From here on this number is used up, also when the power goes off.
    switch(base, name, current)
    why = unwell(services, port, name)
    if why is None:
        os.utime(installed, None)
        sync_dir(installed)
        prune(base, note)
        print(f"{name} runs now; {selected(base, 'before') or 'no version'} is before it.")
        return 0, True
    if current is None:
        stopped = services.stop()
        says = (f"{name} stays selected as the first version; next: sudo -u house "
                "/opt/house/now/house first /etc/house/settings.json; after that: "
                f"systemctl start {' '.join(services.wanted)}.")
        if not stopped:
            says += f" Its programs cannot be stopped. The note stays, and the next command takes {name} away again."
        print(says, file=sys.stderr)
        return 1, stopped
    says = f"No sign of life from {name} ({why}); {current}"
    still = restore(base, current, previous, port, services)
    if ready:
        memory.save_counter(version.not_well(ready.version, ready.counter))
    if still:
        print(f"{says} has no verified sign of life ({still}); {current} is selected now. "
              f"The note stays, and the next command first tries {current} again.", file=sys.stderr)
        return 1, False
    if created:
        remove_version(base, installed)
    print(f"{says} answers again; {current} is selected now.", file=sys.stderr)
    return 1, True

def yes(base, port, services, words, arriving):
    """The owner wants exactly the version that waits. When it was not refused, it does not wait any more."""
    number, checksum = words
    if not re.fullmatch(r"[1-9][0-9]{0,9}", number) or not SUM.fullmatch(checksum):
        raise Problem("yes needs the number and the whole checksum of the version that waits")
    ready = arriving.ready(int(number), checksum)
    parts = ready.version["parts"]
    words = [ready.name, ready.folder / "programs.tar.gz", parts["programs"]["sha256"],
             ready.folder / "panel.tar.gz", parts["panel"]["sha256"]]
    end = put(base, port, services, words, "yes", (arriving.memory, ready))
    remove_version(base, ready.folder)
    return end

def restore(base, current, previous, port, services):
    """Goes back to what was there before, and says why that is not well, or None."""
    set_link(base, "before", previous)
    set_link(base, "now", current)
    return unwell(services, port, current)

def back(base, port, services, arriving):
    """The same as put: how it ends, and whether that was seen."""
    current, previous = chosen(base)
    if not current or not previous or current == previous:
        raise Problem("there is no complete earlier version; now is unchanged")
    arriving.may_go_back(previous)
    write_undo(base, "back", current, previous, previous, False)
    switch(base, previous, current)
    why = unwell(services, port, previous)
    if why is None:
        print(f"Switched from {current} to {previous}; {previous} runs now and {current} is before it.")
        return 0, True
    says = f"{previous} showed no sign of life ({why}); {current} is selected and"
    still = restore(base, current, previous, port, services)
    if still:
        print(f"{says} has no verified sign of life ({still}). "
              f"The note stays, and the next command first tries {current} again.", file=sys.stderr)
        return 1, False
    print(f"{says} answers again.", file=sys.stderr)
    return 1, True

def shows(base, arriving, port=8080, last=Path("/var/lib/house-last")):
    running, before = selected(base, "now"), selected(base, "before")
    pending = base / ".first-take"
    stopped = os.path.lexists(base / ".undo")
    if not stopped and running and pending.exists() and not os.path.lexists(last / "taken"):
        if pending.read_text(encoding="ascii") == running and alive(port):
            check_last_folder(last)
            save_taken(last, [running])
            pending.unlink()
    others = [p.name for p in versions(base) if p.name not in {running, before}]
    print(f"Running now: {running or 'nothing'}.")
    print(f"Before: {before or 'nothing'}.")
    print(f"Others: {', '.join(others) if others else 'none'}.")
    try:
        note = read_undo(base, last)
    except Problem:
        print(".undo does not fit what lies here.")
        return
    if note:
        old = note["now"] or "no version"
        print(f"The last command did not come to a good end. The next one first goes back to {old}.")
        return
    try:
        shows_numbers(base, arriving)
    except (version.Wrong, OSError) as error:
        print(f"{error}.")

def epoch_and_number(folder):
    """The two numbers in the list of a version, or None when it has none, because it came with put."""
    data = kept.read_file(folder / "version.json")
    found = version.read_version(data) if data else None
    return found and (found["epoch"], found["number"])

def shows_numbers(base, arriving):
    """Which version each folder is, what the machine remembers, and what waits."""
    for path in versions(base):
        if found := epoch_and_number(path):
            print(f"{path.name} is version {found[1]} of epoch {found[0]}.")
    counter = arriving.memory.counter()
    if counter is None:
        return
    gone = f" These went back: {', '.join(map(str, counter['went_back']))}." if counter["went_back"] else ""
    print(f"The greatest number here was {counter['number']} of epoch {counter['epoch']}.{gone}")
    print(f"The last word about the newest version was made at {counter['newest']}.")
    waits = epoch_and_number(base / ".waiting")
    if waits and waits > (counter["epoch"], counter["number"]):  # A yes that was stopped has used its number up.
        print("Version {} waits. To take it: yes {} {}".format(waits[1], *arriving.waiting()))

def is_wanted(settings, unit):
    """For the ExecCondition of a unit: 0 starts it, 1 does not start it, and 255 is a mistake that everybody sees."""
    try:
        return 0 if unit in read_settings(settings)[0] else 1
    except Problem as error:
        print(error, file=sys.stderr)
        return 255

def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--at", default="/opt/house", help="release folder (default: /opt/house)")
    parser.add_argument("--last", default="/var/lib/house-last", help="folder for the taken file")
    parser.add_argument("--port", type=int, default=8080, help="port of the house at 127.0.0.1 (default: 8080)")
    parser.add_argument("--systemctl", default="/usr/bin/systemctl", help="the full path of systemctl")
    parser.add_argument("--no-units", action="store_true", help="do not call systemctl")
    parser.add_argument("--proc", default="/proc", help="where the kernel shows what runs (default: /proc)")
    parser.add_argument("--groups", default="/sys/fs/cgroup", help="where it shows the groups of processes")
    parser.add_argument("--settings", default="/etc/house/settings.json", help="the settings of the house")
    parser.add_argument("--start", default="/run/house-release", help="a folder that is empty after each start")
    parser.add_argument("--gh", default="/usr/local/lib/house/gh", help="the full path of gh")
    parser.add_argument("--roots", default="/usr/local/lib/house/roots.jsonl", help="the roots of GitHub")
    parser.add_argument("--owner-keys", default="/usr/local/lib/house/owner.keys", help="the public key of the owner")
    parser.add_argument("--looks", type=int, default=492, help="the number of the user who looks at signatures")
    parser.add_argument("--although-silent", action="store_true",
                        help="go on although the version of before gives no sign of life; only for a person")
    parser.add_argument(
        "command", choices=("put", "offer", "yes", "back", "shows", "take", "last-was", "settle", "wanted")
    )
    parser.add_argument("words", nargs="*")
    args = parser.parse_args()
    if args.although_silent and args.command not in ("put", "take", "yes", "back"):
        parser.error("--although-silent goes only with put, take, yes and back")
    expected = {"put": 5, "yes": 2, "last-was": 1, "wanted": 1}.get(args.command, 0)
    if len(args.words) != expected:
        parser.error(
            "put needs NAME PROGRAMS SHA256 PANEL SHA256; yes needs NUMBER CHECKSUM; last-was needs COMMIT; "
            "wanted needs UNIT; offer, take, back, shows and settle need no arguments"
        )
    if not Path(args.systemctl).is_absolute():
        parser.error("--systemctl needs a full path")
    systemctl = None if args.no_units else args.systemctl
    os.umask(0o022)  # What is unpacked belongs to root, and everybody else may only read it.
    base = Path(args.at).absolute()
    last = Path(args.last).absolute()
    settings = Path(args.settings).absolute()
    if args.command == "wanted":
        return is_wanted(settings, args.words[0])
    try:
        base.mkdir(parents=True, exist_ok=True)
        if base.is_symlink() or base.stat().st_uid != 0 or base.stat().st_mode & 0o022:
            raise Problem("the release folder must be owned and writable only by root")
        memory = kept.Kept(last, base, Path(args.start).absolute())
        files = [Path(path).absolute() for path in (args.gh, args.roots, args.owner_keys)]
        arriving = offered.Offered(memory, signed.Signatures(*files, args.looks), MACHINE)
        if args.command == "offer":
            return offer(base, arriving)
        with lock_file(base, ".release.lock") as lock:
            if args.command == "settle":
                if not wait_for(base, lock):
                    return 0
            elif not lock_now(lock):
                raise Problem("another command of this program is at work")
            if args.command == "shows":
                shows(base, arriving, args.port, last)
                return 0
            note = read_undo(base, last)
            if args.command == "settle":
                cleanup(base)
                if note:
                    settle(base, last, note)
                return 0
            # They are read once, and before anything changes. So they stay the same for the whole command.
            services = Services(base, systemctl, Path(args.proc).absolute(), Path(args.groups).absolute(), settings)
            cleanup(base)
            if note:
                recover(base, last, args.port, services, note, args.although_silent)
            if args.command == "last-was":
                return last_was(last, args.words[0])
            if args.command == "put":
                code, seen = put(base, args.port, services, args.words)
            elif args.command == "take":
                code, seen = take(base, last, args.port, services)
            elif args.command == "yes":
                code, seen = yes(base, args.port, services, args.words, arriving)
            else:
                code, seen = back(base, args.port, services, arriving)
            if seen:
                end_command(base)
            return code
    except (Problem, OSError, ValueError, tarfile.TarError, version.Wrong, signed.NotSigned) as error:
        print(f"Refused or interrupted: {error}; use shows to see what is selected now.", file=sys.stderr)
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
