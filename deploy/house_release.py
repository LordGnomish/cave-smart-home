#!/usr/bin/env python3
"""Atomically install and switch house releases; run as root.

put verifies both archives before extraction, activates NAME, and checks the API for 15 seconds.
back exchanges now and before; a second back therefore moves forward again. shows prints the state.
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
import os
from pathlib import Path
import re
import shutil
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
                raise Problem(f"unsafe archive member: {member.name}")
            name = "/".join(parts)
            if not name and member.isdir():
                continue
            ordinary = member.isfile() or member.isdir()
            valid = name in PROGRAMS and member.isfile() if programs else bool(name) and ordinary
            if not valid or name in seen:
                raise Problem(f"unexpected or duplicate archive member: {member.name}")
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
                raise Problem(f"unreadable archive member: {member.name}")
            place = os.open(path, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o755 if programs else 0o644)
            with source, os.fdopen(place, "wb") as output:
                left = member.size
                while left:
                    block = source.read(min(1024 * 1024, left))
                    if not block:
                        raise Problem(f"short archive member: {member.name}")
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
        if path.name.startswith((".staging-", ".switch-")):
            shutil.rmtree(path) if path.is_dir() and not path.is_symlink() else path.unlink()
            changed = True
    if changed:
        sync_dir(base)
def prune(base):
    running, before = selected(base, "now"), selected(base, "before")
    keep = {p.name for p in versions(base)[:3]} | {running, before}
    changed = False
    for path in versions(base):
        if path.name not in keep:
            shutil.rmtree(path)
            changed = True
    if changed:
        sync_dir(base)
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
def put(base, port, systemctl, words):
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
            stage.rename(installed)
            stage = None
            created = True
            sync_dir(base)
    finally:
        if stage is not None:
            shutil.rmtree(stage, ignore_errors=True)
    switch(base, name, current)
    if restart(systemctl) and alive(port):
        os.utime(installed, None)
        sync_dir(installed)
        prune(base)
        print(f"{name} runs now; {selected(base, 'before') or 'no version'} is before it.")
        return 0
    if restore(base, current, previous, port, systemctl):
        old = f"{current} answers again"
    else:
        old = f"{current} has no verified sign of life" if current else "no old version"
    if created and name not in {current, previous}:
        shutil.rmtree(installed)
        sync_dir(base)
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
    switch(base, previous, current)
    if restart(systemctl) and alive(port):
        print(f"Switched from {current} to {previous}; {previous} runs now and {current} is before it.")
        return 0
    answers = restore(base, current, previous, port, systemctl)
    result = "answers again" if answers else "has no verified sign of life"
    print(f"{previous} showed no sign of life; {current} is selected and {result}.", file=sys.stderr)
    return 1
def shows(base):
    running, before = selected(base, "now"), selected(base, "before")
    others = [p.name for p in versions(base) if p.name not in {running, before}]
    print(f"Running now: {running or 'nothing'}.")
    print(f"Before: {before or 'nothing'}.")
    print(f"Others: {', '.join(others) if others else 'none'}.")
def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--at", default="/opt/house", help="release folder (default: /opt/house)")
    parser.add_argument("--port", type=int, default=8080, help="port of the house at 127.0.0.1 (default: 8080)")
    parser.add_argument("--systemctl", default="/usr/bin/systemctl", help="the full path of systemctl")
    parser.add_argument("--no-units", action="store_true", help="do not call systemctl")
    parser.add_argument("command", choices=("put", "back", "shows"))
    parser.add_argument("words", nargs="*")
    args = parser.parse_args()
    if len(args.words) != (5 if args.command == "put" else 0):
        parser.error("put needs NAME PROGRAMS SHA256 PANEL SHA256; back and shows need no arguments")
    if not Path(args.systemctl).is_absolute():
        parser.error("--systemctl needs a full path")
    systemctl = None if args.no_units else args.systemctl
    os.umask(0o022)  # What is unpacked belongs to root, and everybody else may only read it.
    base = Path(args.at).absolute()
    try:
        base.mkdir(parents=True, exist_ok=True)
        if base.is_symlink() or base.stat().st_uid != 0 or base.stat().st_mode & 0o022:
            raise Problem("the release folder must be owned and writable only by root")
        lock_fd = os.open(base / ".release.lock", os.O_RDWR | os.O_CREAT | os.O_NOFOLLOW, 0o600)
        with os.fdopen(lock_fd, "rb+") as lock:
            fcntl.flock(lock, fcntl.LOCK_EX)
            cleanup(base)
            if args.command == "put":
                return put(base, args.port, systemctl, args.words)
            if args.command == "back":
                return back(base, args.port, systemctl)
            shows(base)
            return 0
    except (Problem, OSError, ValueError, tarfile.TarError) as error:
        print(f"Refused or interrupted: {error}; use shows to see what is selected now.", file=sys.stderr)
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
