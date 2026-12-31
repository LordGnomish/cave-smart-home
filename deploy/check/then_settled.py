"""The start of the machine after a command that was stopped. It runs as root, after on_a_machine.py and all others.

A real start of the machine is not possible here. So all three units are stopped, and the two programs are started
as the machine starts them: they call for house-settle.service, and have to wait for it.
"""
import hashlib
import json
import os
import shutil
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT))
from security.run_program import run_program

BASE = Path("/opt/house")
NOTE = BASE / ".undo"
PROGRAMS = ("house.service", "hue-reader.service")
SETTLE = "house-settle.service"
RELEASE = ["/usr/bin/python3", "-I", "-B", "/usr/local/lib/house/deploy/house_release.py"]


def run(command):
    done = run_program(command, timeout=120, input=b"", capture_output=True)
    return done.returncode, (done.stdout + done.stderr).decode("utf-8", "replace")


def ctl(*words):
    return run(["/usr/bin/systemctl", *words])


def shown(unit, what):
    return ctl("show", "-p", what, "--value", unit)[1].strip()


def runs(unit="house.service"):
    end = time.monotonic() + 60
    while time.monotonic() < end:
        if shown(unit, "ActiveState") == "active":
            return True
        time.sleep(0.5)
    return False


def now():
    link = BASE / "now"
    return link.readlink().name if link.is_symlink() else None


def start_of_the_machine():
    ctl("stop", *PROGRAMS, SETTLE)
    ctl("reset-failed")
    return ctl("start", *PROGRAMS)[0]


def everything():
    """What lies in the folder of the versions, but not the file for the lock."""
    found = {}
    for path in sorted(BASE.rglob("*")):
        if path.name != ".release.lock":
            what = os.readlink(path) if path.is_symlink() else path.read_bytes() if path.is_file() else b""
            found[str(path)] = hashlib.sha256(what.encode() if isinstance(what, str) else what).hexdigest()
    return found


def alarms(since):
    words = ["/usr/bin/journalctl", "--no-pager", "--since", since, "-p", "crit", "-t", "house-down", "-o", "cat"]
    return run(words)[1].splitlines().count("house-settle stays down.")


def what_was_there_comes_back_before_the_house_starts():
    old, new = now(), "2" * 40
    shutil.copytree(BASE / old, BASE / new)
    for link, name in (("now", new), ("before", old)):
        (BASE / link).unlink(missing_ok=True)
        (BASE / link).symlink_to(name)
    NOTE.write_text(json.dumps({"command": "put", "now": old, "before": None, "to": new, "made": True}))
    start_of_the_machine()
    up = runs()
    settled = int(shown(SETTLE, "ActiveEnterTimestampMonotonic"))
    started = int(shown("house.service", "ExecMainStartTimestampMonotonic"))
    there = [path.name for path in (BASE / new, BASE / "before", NOTE) if os.path.lexists(path)]
    good = up and now() == old and there == [".undo"] and 0 < settled <= started
    return good, f"up={up} now={now()} still there={there} settled at {settled} started at {started}"


def the_next_command_hears_from_the_house_and_takes_the_note_away():
    old, was = now(), shown("house.service", "MainPID")
    code, says = run([*RELEASE, "take"])  # It gets nothing to read, so after the way back it refuses.
    good = code == 1 and f"so {old} is selected again" in says and not NOTE.exists() and now() == old and runs()
    return good and shown("house.service", "MainPID") != was, f"code={code} says={says.strip()[:200]}"


def a_restart_of_the_house_does_not_do_it_again():
    before = shown(SETTLE, "InvocationID")
    ctl("restart", "house.service")
    after = shown(SETTLE, "InvocationID")
    return runs() and before == after != "", f"{before} and then {after}"


def a_note_that_does_not_fit_keeps_both_programs_off():
    NOTE.write_text("{")
    before, since = everything(), time.strftime("%Y-%m-%d %H:%M:%S")
    code = start_of_the_machine()
    time.sleep(3)
    states = [shown(unit, "ActiveState") for unit in (*PROGRAMS, SETTLE)]
    told, says = alarms(since), run([*RELEASE, "shows"])[1]
    good = code != 0 and states == ["inactive", "inactive", "failed"] and told == 1
    good = good and ".undo does not fit" in says and everything() == before
    return good, f"code={code} states={states} alarms={told}"


def without_the_note_the_house_starts_again():
    NOTE.unlink()
    code = start_of_the_machine()
    return code == 0 and runs(), f"code={code}"


def main():
    if os.geteuid() != 0 or not Path("/run/house-trial").is_file():
        print("no start: this breaks things, and on_a_machine.py has not set up this machine")
        return 1
    bad = 0
    for trial in (what_was_there_comes_back_before_the_house_starts,
                  the_next_command_hears_from_the_house_and_takes_the_note_away,
                  a_restart_of_the_house_does_not_do_it_again,
                  a_note_that_does_not_fit_keeps_both_programs_off,
                  without_the_note_the_house_starts_again):
        try:
            good, saw = trial()
        except (OSError, ValueError) as error:
            good, saw = False, f"error {error!r}"
        print(f"{'ok' if good else 'no'} {trial.__name__.replace('_', ' ')}\n    saw: {saw}", flush=True)
        bad += not good
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
