#!/usr/bin/env python3
"""Atomically install and switch house releases; run as root.

put verifies both archives before extraction, activates NAME, and checks the API for 15 seconds.
back exchanges now and before; a second back therefore moves forward again. shows prints the state.
A command that was stopped on its way leaves the note .undo, and the next one first goes back to what was there before.
It goes on only when that version gives a sign of life, and until then the note stays. settle does the first half of it
at the start of the machine, before the programs (house-settle.service). shows changes nothing while there is a note.
For a trial --at names another folder than /opt/house, --port another port of the house than 8080, --systemctl
another program than systemctl, and --no-units leaves it out. The house is asked at 127.0.0.1 and nowhere else.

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
from security.run_program import ProgramError, run_program

VERSION = re.compile(r"[0-9a-f]{40}")
DIGEST = re.compile(r"[0-9a-fA-F]{64}")
PROGRAMS = {"house", "hue-reader"}
LIMIT = 200 * 1024 * 1024
SUM = re.compile(r"[0-9a-f]{64}")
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

def read_undo(base):
    path = base / ".undo"
    if not os.path.lexists(path):
        return None
    try:
        note = json.loads(path.read_text(encoding="utf-8"))
        fields = {"command", "now", "before", "to", "made"}
        if not isinstance(note, dict) or set(note) != fields:
            raise ValueError
        if note["command"] not in ("put", "take", "back") or type(note["made"]) is not bool:
            raise ValueError
        if not isinstance(note["to"], str) or not VERSION.fullmatch(note["to"]):
            raise ValueError
        for key in ("now", "before"):
            name = note[key]
            if name is not None and (not isinstance(name, str) or not VERSION.fullmatch(name)):
                raise ValueError
            if name is not None and (not (base / name).is_dir() or (base / name).is_symlink()):
                raise ValueError
        return note
    except (OSError, UnicodeError, ValueError):
        raise Problem(".undo does not fit what lies here") from None

def end_command(base, result=None):
    (base / ".undo").unlink(missing_ok=True)
    sync_dir(base)
    return result

def remove_version(base, path):
    if not os.path.lexists(path):
        return
    staging = base / f".staging-{os.getpid()}"
    path.rename(staging)
    sync_dir(base)
    shutil.rmtree(staging)
    sync_dir(base)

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
def cleanup(base):
    changed = False
    for path in base.iterdir():
        if path.name.startswith((".staging-", ".switch-", ".incoming-")):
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
def restart(systemctl):
    if systemctl is None:
        return True
    units = ["house.service", "hue-reader.service"]
    try:
        run_program([systemctl, "reset-failed", *units], timeout=60)
        run_program([systemctl, "restart", *units], timeout=120, check=True)
        return True
    except (OSError, ProgramError):
        return False
def alive(port):
    deadline = time.monotonic() + 15
    while time.monotonic() < deadline:
        with contextlib.closing(http.client.HTTPConnection("127.0.0.1", port, timeout=1)) as connection:
            with contextlib.suppress(OSError, http.client.HTTPException):
                connection.request("GET", "/api/home/v2/names")
                if connection.getresponse().status in (401, 503):
                    return True
        time.sleep(0.2)
    return False
def stop_first(systemctl):
    if systemctl is None:
        return
    units = ["house.service", "hue-reader.service"]
    for action, timeout in (("stop", 120), ("reset-failed", 60)):
        try:
            run_program([systemctl, action, *units], timeout=timeout)
        except (OSError, ProgramError):
            pass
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
    """Selects what was selected before a command that was stopped. True when that command had come to its end."""
    history = read_taken(last) if note["command"] == "take" else None
    finished = bool(history) and history[-1] == note["to"]
    if finished or note["now"] is None:  # This word is only about the very first version.
        (base / ".first-take").unlink(missing_ok=True)
    if not finished:
        set_link(base, "before", note["before"])
        set_link(base, "now", note["now"])
        if note["made"]:
            remove_version(base, base / note["to"])
    return finished

def settle(base, last):
    """At the start of the machine, before the programs. The note stays until a command has heard from the house."""
    note = read_undo(base)
    if note is None:
        return
    if put_back(base, last, note):
        end_command(base)
        return
    print(f"The last command was stopped, so {note['now'] or 'no version'} is selected again.")

def recover(base, last, port, systemctl):
    """Before every command that changes something. It goes on only when the version of before gives a sign of life."""
    note = read_undo(base)
    if note is None:
        return
    if not put_back(base, last, note):
        if note["now"] is None:
            stop_first(systemctl)
        elif not (restart(systemctl) and alive(port)):
            old = note["now"]
            raise Problem(f"the last command was stopped, {old} is selected again, and it gives no sign of life")
        print(f"The last command was stopped, so {note['now'] or 'no version'} is selected again.")
    end_command(base)

def take(base, last, port, systemctl):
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
        result = put(base, port, systemctl, [
            name, str(folder / "programs.tar.gz"), sums[0], str(folder / "panel.tar.gz"), sums[1],
        ], command="take")
        pending = base / ".first-take"
        if current is None and selected(base, "now") == name:
            pending.write_text(name, encoding="ascii")
        if result == 0:
            save_taken(last, (history or []) + [name])
            pending.unlink(missing_ok=True)
        return result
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
def put(base, port, systemctl, words, command="put"):
    name, programs, programs_sum, panel, panel_sum = words
    if not VERSION.fullmatch(name):
        raise Problem("NAME must be exactly 40 lowercase hexadecimal characters")
    current, previous = selected(base, "now"), selected(base, "before")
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
    switch(base, name, current)
    running = restart(systemctl) and alive(port)
    if current is None and not running:
        stop_first(systemctl)
        print(
            f"{name} stays selected as the first version; next: sudo -u house "
            "/opt/house/now/house first /etc/house/settings.json; after that: "
            "systemctl start house.service hue-reader.service.",
            file=sys.stderr,
        )
        return 1
    if running:
        os.utime(installed, None)
        sync_dir(installed)
        prune(base, note)
        print(f"{name} runs now; {selected(base, 'before') or 'no version'} is before it.")
        return 0
    if restore(base, current, previous, port, systemctl):
        old = f"{current} answers again"
    else:
        old = f"{current} has no verified sign of life" if current else "no old version"
    if created and name not in {current, previous}:
        remove_version(base, installed)
    print(f"No sign of life from {name}; {old}; {current or 'no version'} is selected now.", file=sys.stderr)
    return 1
def restore(base, current, previous, port, systemctl):
    set_link(base, "before", previous)
    set_link(base, "now", current)
    restarted = restart(systemctl)
    answered = bool(current and alive(port))
    return restarted and answered
def back(base, port, systemctl):
    current, previous = selected(base, "now"), selected(base, "before")
    if not current or not previous or current == previous or not (base / previous).is_dir():
        raise Problem("there is no complete earlier version; now is unchanged")
    write_undo(base, "back", current, previous, previous, False)
    switch(base, previous, current)
    if restart(systemctl) and alive(port):
        print(f"Switched from {current} to {previous}; {previous} runs now and {current} is before it.")
        return 0
    answers = restore(base, current, previous, port, systemctl)
    result = "answers again" if answers else "has no verified sign of life"
    print(f"{previous} showed no sign of life; {current} is selected and {result}.", file=sys.stderr)
    return 1
def shows(base, port=8080, last=Path("/var/lib/house-last")):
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
        note = read_undo(base)
    except Problem:
        print(".undo does not fit what lies here.")
        return
    if note:
        print(f"The last command was stopped. The next one first goes back to {note['now'] or 'no version'}.")
def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--at", default="/opt/house", help="release folder (default: /opt/house)")
    parser.add_argument("--last", default="/var/lib/house-last", help="folder for the taken file")
    parser.add_argument("--port", type=int, default=8080, help="port of the house at 127.0.0.1 (default: 8080)")
    parser.add_argument("--systemctl", default="/usr/bin/systemctl", help="the full path of systemctl")
    parser.add_argument("--no-units", action="store_true", help="do not call systemctl")
    parser.add_argument("command", choices=("put", "back", "shows", "take", "last-was", "settle"))
    parser.add_argument("words", nargs="*")
    args = parser.parse_args()
    expected = 5 if args.command == "put" else 1 if args.command == "last-was" else 0
    if len(args.words) != expected:
        parser.error(
            "put needs NAME PROGRAMS SHA256 PANEL SHA256; last-was needs COMMIT; "
            "take, back, shows and settle need no arguments"
        )
    if not Path(args.systemctl).is_absolute():
        parser.error("--systemctl needs a full path")
    systemctl = None if args.no_units else args.systemctl
    os.umask(0o022)  # What is unpacked belongs to root, and everybody else may only read it.
    base = Path(args.at).absolute()
    last = Path(args.last).absolute()
    try:
        base.mkdir(parents=True, exist_ok=True)
        if base.is_symlink() or base.stat().st_uid != 0 or base.stat().st_mode & 0o022:
            raise Problem("the release folder must be owned and writable only by root")
        lock_fd = os.open(base / ".release.lock", os.O_RDWR | os.O_CREAT | os.O_NOFOLLOW, 0o600)
        with os.fdopen(lock_fd, "rb+") as lock:
            try:
                fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
            except BlockingIOError:
                if args.command == "settle":
                    return 0
                raise Problem("another command of this program is at work") from None
            if args.command == "shows":
                shows(base, args.port, last)
                return 0
            cleanup(base)
            if args.command == "settle":
                settle(base, last)
                return 0
            recover(base, last, args.port, systemctl)
            if args.command == "put":
                return end_command(base, put(base, args.port, systemctl, args.words))
            if args.command == "take":
                return end_command(base, take(base, last, args.port, systemctl))
            if args.command == "back":
                return end_command(base, back(base, args.port, systemctl))
            return last_was(last, args.words[0])
    except (Problem, OSError, ValueError, tarfile.TarError) as error:
        print(f"Refused or interrupted: {error}; use shows to see what is selected now.", file=sys.stderr)
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
