"""The start of the machine after a command that was stopped. It runs as root, after on_a_machine.py and all others.

A real start of the machine is not possible here. So all three units are stopped, and the two programs are started
as the machine starts them: they call for house-settle.service, and have to wait for it.
"""
import contextlib
import fcntl
import hashlib
import json
import os
import shutil
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT))
from deploy.house_release import Services
from deploy.house_release import wanted_services
from security.run_program import ProgramError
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


def the_start_waits_while_the_lock_is_held(new):
    """Start both programs as the machine does, without waiting, and look for five seconds."""
    ctl("start", "--no-block", *PROGRAMS)
    held = True
    looks = []
    end = time.monotonic() + 5
    while time.monotonic() < end:
        state = shown(SETTLE, "ActiveState")
        pids = [shown(unit, "MainPID") for unit in PROGRAMS]
        where = now()
        looks.append(f"settle={state} pids={pids} now={where}")
        if state != "activating":
            held = False
        if pids != ["0", "0"]:
            held = False
        if where != new:
            held = False
        time.sleep(0.5)
    return held, looks


def the_start_of_the_machine_waits_for_a_command_at_work():
    old, new = now(), "3" * 40
    shutil.copytree(BASE / old, BASE / new)
    for link, name in (("now", new), ("before", old)):
        (BASE / link).unlink(missing_ok=True)
        (BASE / link).symlink_to(name)
    NOTE.write_text(json.dumps({"command": "put", "now": old, "before": None, "to": new, "made": True}))
    ctl("stop", *PROGRAMS, SETTLE)
    ctl("reset-failed")
    lock = os.open(str(BASE / ".release.lock"), os.O_RDWR | os.O_CREAT, 0o644)
    try:
        fcntl.flock(lock, fcntl.LOCK_EX)
        held, looks = the_start_waits_while_the_lock_is_held(new)
        fcntl.flock(lock, fcntl.LOCK_UN)
        up = runs()
        settled = int(shown(SETTLE, "ActiveEnterTimestampMonotonic"))
        started = int(shown("house.service", "ExecMainStartTimestampMonotonic"))
        there = [path.name for path in (BASE / new, BASE / "before", NOTE) if os.path.lexists(path)]
        good = up and held and now() == old and there == [".undo"] and 0 < settled <= started
        saw = f"held={held} last look={looks[-1] if looks else '-'} up={up} now={now()} still there={there}"
        saw += f" settled at {settled} started at {started}"
        saw += "; the note is still there, and the next trial begins with take, which takes it away"
    finally:
        os.close(lock)
    return good, saw


def back_starts(target):
    """Run back and say whether the house then runs the version that target names."""
    code, says = run([*RELEASE, "back"])
    pid = shown("house.service", "MainPID")
    exe = os.readlink(f"/proc/{pid}/exe") if pid not in ("", "0") else ""
    wanted = os.path.realpath(BASE / target / "house")
    settle = shown(SETTLE, "ActiveState")
    house = shown("house.service", "ActiveState")
    good = code == 0 and now() == target and not NOTE.exists()
    good = good and settle == "active" and house == "active" and exe == wanted
    saw = f"code={code} now={now()} settle={settle} house={house} pid={pid} exe={exe} wanted={wanted}"
    saw += f" says={says.strip()[:200]}"
    return good, saw


def a_command_at_work_gets_the_start_it_asks_for():
    old = now()
    code, says = run([*RELEASE, "take"])  # Nothing to read: it goes back, hears from the house, refuses.
    took = code == 1 and not NOTE.exists() and now() == old and runs()
    new = "4" * 40
    shutil.copytree(BASE / old, BASE / new)
    (BASE / "before").unlink(missing_ok=True)
    (BASE / "before").symlink_to(new)
    ctl("stop", *PROGRAMS, SETTLE)
    ctl("reset-failed")
    try:
        first, saw_first = back_starts(new)
        second, saw_second = back_starts(old)
    finally:
        shutil.rmtree(BASE / new, ignore_errors=True)
        (BASE / "before").unlink(missing_ok=True)
    good = took and first and second
    saw = f"take code={code} took={took} says={says.strip()[:120]}"
    saw += f"\n    first: {saw_first}\n    second: {saw_second}"
    return good, saw


def services():
    """The class of the program itself, with the real systemd and the real kernel. Its tests only play them."""
    wanted = wanted_services(Path("/etc/house/settings.json"))
    return Services(BASE, "/usr/bin/systemctl", Path("/proc"), Path("/sys/fs/cgroup"), wanted)


def the_program_sees_what_runs_and_what_is_over():
    ctl("start", "house.service")
    wrong = services().what_is_wrong(now()) if runs() else "it does not start"
    other = services().what_is_wrong("0" * 40)
    stopped = services().stop()
    after = {unit: state["over"] for unit, state in services().look().items()}
    started = ctl("start", "house.service")[0] == 0 and runs()
    good = wrong is None and other == "house.service runs another version"
    saw = f"wrong={wrong} for another version: {other} stopped={stopped} over={after} started={started}"
    return good and stopped and all(after.values()) and started, saw


def a_reader_that_nobody_wants_does_not_start():
    """Somebody has enabled it, and the settings do not name it. So the start of the machine passes it over."""
    ctl("enable", PROGRAMS[1])
    code = start_of_the_machine()
    result, state = shown(PROGRAMS[1], "Result"), shown(PROGRAMS[1], "ActiveState")
    up, over = runs(), services().look()[PROGRAMS[1]]["over"]
    ctl("disable", PROGRAMS[1])
    good = code == 0 and up and over and (state, result) == ("inactive", "exec-condition")
    return good, f"code={code} house up={up} reader={state} result={result} over={over}"


def a_process_that_is_left_behind_is_seen():
    """systemd says that the service is inactive, and a process of it still runs."""
    extra = Path("/etc/systemd/system/house.service.d/left.conf")
    extra.parent.mkdir(exist_ok=True)
    extra.write_text("[Service]\nKillMode=process\nExecStartPost=/bin/sh -c '/usr/bin/sleep 300 &'\n")
    try:
        ctl("daemon-reload")
        ctl("restart", "house.service")
        up, stopped = runs(), services().stop()
        state = shown("house.service", "ActiveState")
    finally:
        with contextlib.suppress(OSError):
            Path("/sys/fs/cgroup/system.slice/house.service/cgroup.kill").write_text("1")
        extra.unlink()
        ctl("daemon-reload")
    then = services().stop()
    started = ctl("start", "house.service")[0] == 0 and runs()
    saw = f"up={up} state={state} stopped={stopped}, and without that process {then} started={started}"
    return up and state == "inactive" and not stopped and then and started, saw


def a_reader_that_the_settings_name_has_to_run():
    """Its folder is not there, so it cannot run. No version is well until the settings do not name it any more."""
    old, new = now(), "5" * 40
    shutil.copytree(BASE / old, BASE / new)
    (BASE / "before").unlink(missing_ok=True)
    (BASE / "before").symlink_to(new)
    named = Path("/run/house-trial-settings.json")
    named.write_text(json.dumps({"readers": [{"user": 491, "things": ["lamp-1"]}]}))
    try:
        code, says = run([*RELEASE, "--settings", str(named), "back"])
        stayed = NOTE.exists() and now() == old
        refused = run([*RELEASE, "--settings", str(named), "take"])
        held = NOTE.exists() and f"no sign of life ({PROGRAMS[1]} does not run)" in refused[1]
        last = run([*RELEASE, "take"])  # Nothing to read: it goes back, hears from the house, and refuses.
        gone = not NOTE.exists() and f"so {old} is selected again" in last[1] and runs()
        off = shown(PROGRAMS[1], "ActiveState")
    finally:
        named.unlink()
        shutil.rmtree(BASE / new)
        (BASE / "before").unlink(missing_ok=True)
    good = code == 1 and says.count(f"({PROGRAMS[1]} does not run)") == 2 and stayed and held and gone
    saw = f"code={code} stayed={stayed} held={held} gone={gone} reader={off} says={says.strip()[:300]}"
    return good and off == "inactive", saw


def main():
    if os.geteuid() != 0 or not Path("/run/house-trial").is_file():
        print("no start: this breaks things, and on_a_machine.py has not set up this machine")
        return 1
    bad = 0
    for trial in (what_was_there_comes_back_before_the_house_starts,
                  the_next_command_hears_from_the_house_and_takes_the_note_away,
                  a_restart_of_the_house_does_not_do_it_again,
                  a_note_that_does_not_fit_keeps_both_programs_off,
                  without_the_note_the_house_starts_again,
                  the_start_of_the_machine_waits_for_a_command_at_work,
                  a_command_at_work_gets_the_start_it_asks_for,
                  the_program_sees_what_runs_and_what_is_over,
                  a_reader_that_nobody_wants_does_not_start,
                  a_process_that_is_left_behind_is_seen,
                  a_reader_that_the_settings_name_has_to_run):
        try:
            good, saw = trial()
        except (OSError, ValueError, ProgramError) as error:
            good, saw = False, f"error {error!r}"
        print(f"{'ok' if good else 'no'} {trial.__name__.replace('_', ' ')}\n    saw: {saw}", flush=True)
        bad += not good
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
