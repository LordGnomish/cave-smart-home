#!/usr/bin/env python3
"""Atomically install and switch house releases; run as root.

put verifies both archives before extraction, activates NAME, and checks the API for 15 seconds.
back exchanges now and before; a second back therefore moves forward again. shows prints the state.
--at selects /opt/house, --ask selects the API base address, and --no-units omits systemctl.

Examples:
  python3 deploy/house_release.py put NAME programs.tar.gz SHA256 panel.tar.gz SHA256
  python3 deploy/house_release.py back
  python3 deploy/house_release.py shows
"""
import argparse
import fcntl
import hashlib
import filecmp
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tarfile
import tempfile
import time
import urllib.error
import urllib.request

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
    temporary = base / f".switch-{os.getpid()}"
    temporary.unlink(missing_ok=True)
    os.symlink(name, temporary)
    os.replace(temporary, base / link)
    sync_dir(base)


def switch(base, target, current):
    if current and current != target:
        set_link(base, "before", current)
    set_link(base, "now", target)


def checked_archive(archive, expected):
    path = Path(archive)
    if not DIGEST.fullmatch(expected) or not path.is_file() or path.stat().st_size > LIMIT:
        raise Problem(f"bad archive size or checksum argument: {archive}")
    digest = hashlib.sha256()
    with path.open("rb") as source:
        for block in iter(lambda: source.read(1024 * 1024), b""):
            digest.update(block)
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
            with source, path.open("xb") as output:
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


def finish_tree(top):
    for here, folders, files in os.walk(top, topdown=False):
        for name in files:
            path = Path(here, name)
            executable = path.parent == top and path.name in PROGRAMS
            os.chown(path, 0, 0)
            os.chmod(path, 0o755 if executable else 0o644)
            with path.open("rb") as opened:
                os.fsync(opened.fileno())
        for name in folders:
            path = Path(here, name)
            os.chown(path, 0, 0)
            os.chmod(path, 0o755)
        os.chown(here, 0, 0)
        os.chmod(here, 0o755)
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


def restart(skip):
    if skip:
        return True
    try:
        subprocess.run(["systemctl", "restart", "house.service", "hue-reader.service"], check=True)
        return True
    except (OSError, subprocess.CalledProcessError):
        return False


def alive(address):
    opener = urllib.request.build_opener(urllib.request.ProxyHandler({}))
    url = address.rstrip("/") + "/api/home/v2/names"
    deadline = time.monotonic() + 15
    while time.monotonic() < deadline:
        try:
            with opener.open(url, timeout=1) as response:
                if response.status in (401, 503):
                    return True
        except urllib.error.HTTPError as error:
            if error.code in (401, 503):
                return True
            error.close()
        except (urllib.error.URLError, OSError, ValueError):
            pass
        time.sleep(0.2)
    return False


def put(base, address, skip, words):
    name, programs, programs_sum, panel, panel_sum = words
    if not VERSION.fullmatch(name):
        raise Problem("NAME must be exactly 40 lowercase hexadecimal characters")
    checked_archive(programs, programs_sum)
    checked_archive(panel, panel_sum)
    current = selected(base, "now")
    installed, stage = base / name, None
    try:
        stage = Path(tempfile.mkdtemp(prefix=".staging-", dir=base))
        (stage / "panel").mkdir()
        unpack(programs, stage, True)
        unpack(panel, stage / "panel", False)
        finish_tree(stage)
        if os.path.lexists(installed):
            if not installed.is_dir() or installed.is_symlink() or not same_tree(stage, installed):
                raise Problem(f"{name} already exists with different bytes; now is unchanged")
            shutil.rmtree(stage)
            stage = None
            os.utime(installed, None)
            sync_dir(installed)
        else:
            stage.rename(installed)
            stage = None
            sync_dir(base)
    finally:
        if stage is not None:
            shutil.rmtree(stage, ignore_errors=True)
    fallback = current if current != name else selected(base, "before")
    switch(base, name, current)
    if restart(skip) and alive(address):
        prune(base)
        print(f"{name} runs now; {selected(base, 'before') or 'no version'} is before it.")
        return 0
    if fallback and fallback != name:
        switch(base, fallback, name)
    elif current is None:
        (base / "now").unlink(missing_ok=True)
        sync_dir(base)
    restart(skip)
    print(f"No sign of life from {name}; {selected(base, 'now') or 'no version'} is selected now.", file=sys.stderr)
    return 1


def back(base, address, skip):
    current, previous = selected(base, "now"), selected(base, "before")
    if not current or not previous or not (base / previous).is_dir():
        raise Problem("there is no complete earlier version; now is unchanged")
    switch(base, previous, current)
    if restart(skip) and alive(address):
        print(f"Switched from {current} to {previous}; {previous} runs now and {current} is before it.")
        return 0
    switch(base, current, previous)
    restart(skip)
    print(f"{previous} showed no sign of life; {current} runs now and {previous} is before it.", file=sys.stderr)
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
    parser.add_argument("--ask", default="http://127.0.0.1:8080", help="API base address, including its port")
    parser.add_argument("--no-units", action="store_true", help="do not call systemctl")
    parser.add_argument("command", choices=("put", "back", "shows"))
    parser.add_argument("words", nargs="*")
    args = parser.parse_args()
    if len(args.words) != (5 if args.command == "put" else 0):
        parser.error("put needs NAME PROGRAMS SHA256 PANEL SHA256; back and shows need no arguments")
    base = Path(args.at).absolute()
    try:
        base.mkdir(parents=True, exist_ok=True)
        lock_fd = os.open(base / ".release.lock", os.O_RDWR | os.O_CREAT, 0o600)
        with os.fdopen(lock_fd, "rb+") as lock:
            fcntl.flock(lock, fcntl.LOCK_EX)
            cleanup(base)
            if args.command == "put":
                return put(base, args.ask, args.no_units, args.words)
            if args.command == "back":
                return back(base, args.ask, args.no_units)
            shows(base)
            return 0
    except (Problem, OSError, ValueError, tarfile.TarError) as error:
        print(f"Refused or interrupted: {error}; use shows to see what is selected now.", file=sys.stderr)
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
