#!/usr/bin/env python3
"""Look whether everything at the house is as it was left; run as root. It repairs nothing, and nobody waits for it.

look says each thing that is not in one sentence: a command that has not come to a good end, versions, services and
rules that somebody has changed by hand, files in /etc, and what the machine remembers about new versions. It never
takes the lock of the commands. While one is at work, or when one came meanwhile, only the first of these counts.
Without --said it ends with a 1 when there is something to say. With --said FILE it ends with a 0 and says only what is
new since the last time (<2>, an alarm for the journal) and what is over (<5>).
installed says that the machine is right now: what is loaded, and every file in /etc. Whoever has just installed it, or
has changed something on purpose, says that. What belongs to the home and may change stands in /etc/house/owner.list,
one path below /etc in a line, and a folder ends with a /.
"""
import argparse
import json
import os
import sys
import time
from datetime import datetime
from datetime import timedelta
from pathlib import Path

# python3 -I leaves this folder out.
sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from deploy import house_release
from deploy import kept
from deploy import left
from deploy import loaded
from deploy import version

UNITS = [
    "house.service", "hue-reader.service", "house-settle.service", "house-look.service",
    "house-look.timer", "caddy.service", "nftables.service",
]
UNDO = "a command has not come to a good end for more than 20 minutes"
DIFFERENT = "the counter is not the same in both places"
PUT_BACK = "this machine was put back, and the owner has not said from where it goes on"
STALE = "no word about the newest version has come for more than three days"
CLOCK = "the clock is earlier than the time that this machine has counted"
OWNERS = "house/owner.list"
MOST = 64 * 1024 * 1024  # The list of the machine has a line for each file in /etc.


def unique(items):
    return list(dict.fromkeys(items))


def checked(part, args, out, label):
    """A part that cannot be looked at says that, and the other ones go on."""
    try:
        part(args, out)
    except (house_release.Problem, version.Wrong, OSError) as error:
        out.append(str(error))
    except (ValueError, KeyError, TypeError, AttributeError):
        out.append(f"the list for {label} is not right")


def command_runs(base):
    """Whether a command holds its lock. Nobody takes it for that, not for a moment, so no command is refused."""
    try:
        info = (base / ".release.lock").stat()
    except FileNotFoundError:
        return False
    name = f"{os.major(info.st_dev):02x}:{os.minor(info.st_dev):02x}:{info.st_ino}"
    for line in Path("/proc/locks").read_text().splitlines():
        words = line.split()
        if len(words) > 5 and words[5] == name:
            return True
    return False


def mark(path):
    try:
        info = path.stat()
    except FileNotFoundError:
        return None
    return info.st_ino, info.st_ctime_ns


def signature(last, base):
    """What every command changes."""
    paths = (last / "left.json", last / "counter.json", base / ".undo", base / "counter.json")
    return tuple(mark(path) for path in paths)


def part_one(args, out):
    try:
        modified = (args.at / ".undo").stat().st_mtime
    except FileNotFoundError:
        return
    if time.time() - modified > 1200:
        out.append(UNDO)


def part_two(args, out):
    note = house_release.read_undo(args.at, args.last)
    moves = note["to"] if note else None
    out.extend(left.look(args.last, args.at, moves))
    if note:
        return
    name = house_release.selected(args.at, "now")
    if name is None:
        return
    services = house_release.Services(args.at, str(args.systemctl), args.proc, args.groups, args.settings)
    wrong = services.what_is_wrong(name)
    if wrong:
        out.append(wrong)


def owners(etc):
    data = kept.read_file(etc / OWNERS) or b""
    return [line for line in os.fsdecode(data).split("\n") if line]


def home_path(name, path):
    if path.endswith("/"):
        return name == path[:-1] or name.startswith(path)
    return name == path


def without_home(tree, paths):
    return {
        name: value for name, value in tree.items()
        if name == OWNERS or not any(home_path(name, path) for path in paths)
    }


def read_machine(args):
    return {"loaded": loaded.read_loaded(args.systemctl, args.nft, UNITS), "etc": left.read_tree(args.etc)}


def part_three(args, out):
    data = kept.read_file(args.last / "look" / "machine.json", MOST)
    if data is None:
        out.append("nobody has said yet how the machine has to be (installed)")
        return
    was, now, paths = json.loads(data), read_machine(args), owners(args.etc)
    out.extend(loaded.differences(was["loaded"], now["loaded"]))
    both = (without_home(machine["etc"], paths) for machine in (was, now))
    out.extend("/etc/" + sentence for sentence in left.differences(*both))


def part_four(args, out):
    memory = kept.Kept(args.last, args.at, args.start)
    places = []
    for folder in (args.last, args.at):
        try:
            places.append(memory.place(folder))
        except version.Wrong as error:
            out.append(str(error))
    if places == [None, None]:
        return
    if len(places) == 2 and places[0] != places[1]:
        out.append(DIFFERENT)
    counter = memory.counter()
    if memory.generation() != counter["generation"]:
        out.append(PUT_BACK)
    current = memory.now(keep=False)
    if datetime.fromisoformat(counter["newest"]) < current - timedelta(days=3):
        out.append(STALE)
    if current.timestamp() > time.time() + 600:
        out.append(CLOCK)
    until = version.read_trust(kept.read_file(args.last / "trust.json"))["until"]
    if datetime.fromisoformat(until) < current + timedelta(days=30):
        out.append(f"trust.json ends at {until}")


def look(args):
    before = signature(args.last, args.at)
    partial = command_runs(args.at)
    out = []
    checked(part_one, args, out, "commands")
    first = len(out)
    if not partial:
        checked(part_two, args, out, "versions")
        checked(part_three, args, out, "machine")
        checked(part_four, args, out, "newest")
        partial = command_runs(args.at) or signature(args.last, args.at) != before
    out = unique(out[:first] if partial else out)
    if args.said is not None:
        return journal(args.said, out, partial)
    for sentence in out:
        print(sentence)
    if out:
        return 1
    print("A command is at work, so nobody can say it now." if partial else "Everything is as it was left.")
    return 0


def old_sentences(path):
    try:
        old = json.loads(kept.read_file(path, MOST) or b"[]")
    except (ValueError, version.Wrong):
        return []
    return old if isinstance(old, list) and all(isinstance(sentence, str) for sentence in old) else []


def journal(path, current, partial):
    """Says what is new and what is over. While a command is at work nobody knows that but for the first part."""
    old = old_sentences(path)
    unknown = [sentence for sentence in old if partial and sentence not in (UNDO, *current)]
    for sentence in current:
        if sentence not in old:
            print("<2>" + sentence)
    for sentence in old:
        if sentence not in (*current, *unknown):
            print("<5>This is over: " + sentence)
    kept.write_file(path, json.dumps(current + unknown).encode())
    return 0


def installed(args):
    """All of /etc, also what belongs to the home, because the list of the home can become shorter."""
    data = json.dumps(read_machine(args)).encode()
    folder = args.last / "look"  # Only for root. The list has a checksum of each file, also of a short secret.
    folder.mkdir(mode=0o700, exist_ok=True)
    folder.chmod(0o700)
    kept.write_file(folder / "machine.json", data)
    print("From now on the machine has to stay like this.")
    return 0


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    defaults = (
        ("at", "/opt/house"), ("last", "/var/lib/house-last"), ("start", "/run/house-release"),
        ("etc", "/etc"), ("settings", "/etc/house/settings.json"), ("systemctl", "/usr/bin/systemctl"),
        ("nft", "/usr/sbin/nft"), ("proc", "/proc"), ("groups", "/sys/fs/cgroup"),
    )
    for name, default in defaults:
        parser.add_argument("--" + name, type=Path, default=Path(default), help=f"for a trial (default: {default})")
    parser.add_argument("--said", type=Path, help="say only what is new since the last time, which stands in this file")
    parser.add_argument("command", choices=("look", "installed"))
    args = parser.parse_args()
    return installed(args) if args.command == "installed" else look(args)


if __name__ == "__main__":
    sys.exit(main())
