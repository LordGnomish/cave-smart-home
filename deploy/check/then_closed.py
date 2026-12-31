#!/usr/bin/env python3
"""What the closed machine must refuse and what it must survive, run as root after on_a_machine.py."""

import hashlib
import json
import os
import pwd
import socket
import sys
import threading
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
DEPLOY = ROOT / "deploy"
# Only security/run_program.py may start a program.
sys.path.insert(0, str(ROOT))
from security.run_program import ProgramError, run_program, running_program

SETTINGS = Path("/etc/house/settings.json")
HOUSE = "/opt/house/now/house"
MACHINE = Path("/run/house-machine/machine")
LAST = "/var/lib/house-last"
DISK = "/var/lib/house-last.disk"
OTHER = "10.99.0.9"  # An address of this machine that is not the loopback one, so somebody can really answer there.
REFUSAL = "user: only the user of the program can say this, for example with sudo -u."
CMDS = ["first", "owner-again", "the-clock-is-right", "book-from-backup"]
SKIP = {
    "ExecStart",
    "ExecCondition",
    "Type",
    "StandardError",
    "StandardOutput",
    "StandardInput",
    "Restart",
    "RestartSec",
    "OnFailure",
    "RuntimeDirectory",
    "RuntimeDirectoryMode",
    "RuntimeDirectoryPreserve",
}
STATE = {}
COUNT = [0]


def run(cmd, timeout=30, stdin=b""):
    argv = [str(part) for part in cmd]
    try:
        p = run_program(argv, timeout=timeout, input=stdin, capture_output=True)
    except ProgramError:
        return -1, "timeout after %ds" % timeout
    return p.returncode, (p.stdout + p.stderr).decode("utf-8", "replace")


def ctl(*args, timeout=30):
    return run(["/usr/bin/systemctl", *args], timeout)


def active(u):
    return ctl("is-active", u, timeout=15)[1].strip()


def wait_state(unit, want, timeout):
    end = time.monotonic() + timeout
    while time.monotonic() < end and active(unit) != want:
        time.sleep(1)
    return active(unit) == want


def mainpid(u):
    o = ctl("show", "-p", "MainPID", "--value", u, timeout=15)[1].strip()
    return int(o) if o.isdigit() else 0


def user_exists(name):
    return name in {p.pw_name for p in pwd.getpwall()}


def as_user(user, argv, timeout=30, stdin=b""):
    pw = pwd.getpwnam(user)
    return run(
        ["/usr/bin/setpriv", "--reuid=%d" % pw.pw_uid, "--regid=%d" % pw.pw_gid, "--init-groups", *argv], timeout, stdin
    )


def pick(deploy_name, installed):
    path = Path(installed)
    return path if path.is_file() else DEPLOY / deploy_name


HOUSE_U = pick("house.service", "/etc/systemd/system/house.service")
READER_U = pick("hue-reader.service", "/etc/systemd/system/hue-reader.service")


def unit_props(path):
    props, inside = [], False
    for line in path.read_text().splitlines():
        if line.startswith("["):
            inside = line.strip() == "[Service]"
        elif inside and "=" in line and not line.lstrip().startswith("#"):
            key, val = line.split("=", 1)
            if key.strip() not in SKIP:
                props.append("%s=%s" % (key.strip(), val.strip()))
    return props


def in_sandbox(unit, code, timeout=90):
    COUNT[0] += 1
    name = "then-closed-%d-%d" % (os.getpid(), COUNT[0])
    cmd = ["/usr/bin/systemd-run", "--unit=" + name, "--pipe", "--wait", "--quiet", "--collect"]
    cmd += [x for prop in unit_props(unit) for x in ("-p", prop)]
    rc, out = run(cmd + ["--", "/usr/bin/python3", "-I", "-B", "-c", code], timeout)
    if rc == -1:
        ctl("stop", name + ".service", timeout=20)
    return rc, out.strip()


def sandbox_all(unit, checks):
    ok, seen = True, []
    for code, wants in checks:
        rc, out = in_sandbox(unit, code)
        ok = ok and all(w in out for w in wants)
        seen.append("%s -> %s" % ("+".join(wants), out.replace("\n", " | ") or "rc=%d" % rc))
    return ok, "; ".join(seen)


def book_paths():
    s = json.loads(SETTINGS.read_text())
    return s["book"], s["last_book"]


def hash_state():
    return hashlib.sha256(b"".join(Path(p).read_bytes() for p in (*book_paths(), str(SETTINGS)))).hexdigest()


def whole_book():
    """The number of the book, and what stands behind it and in the settings. None while the second file names another
    book as the last one, or announces the next one."""
    book, last = (Path(path).read_text() for path in book_paths())
    number, _, says = book.partition("\n")
    stamp = {"number": int(number), "sha256": hashlib.sha256(book.encode()).hexdigest()}
    files = json.loads(last)
    fits = files["last"] == stamp and files["next"] is None
    return (stamp["number"], json.loads(says), SETTINGS.read_text()) if fits else None


def waits_for_book(wanted=None):
    """The book as soon as it is whole, or only the wanted one. None when it has not come after ten seconds."""
    end = time.monotonic() + 10
    while time.monotonic() < end:
        book = whole_book()
        if book and wanted in (None, book):
            return book
        time.sleep(0.1)
    return None


def ensure_down():
    if active("house.service") == "active":
        ctl("stop", "house.service", timeout=60)
    return wait_state("house.service", "inactive", 90)


def ensure_up():
    if active("house.service") != "active":
        ctl("start", "house.service", timeout=60)
    return wait_state("house.service", "active", 90)


def snip_list(path):
    return (
        "import os\ntry:\n    os.listdir(%r)\n    print('entered')\n"
        "except OSError as e:\n    print('denied', e.errno)\n" % path
    )


def snip_write(path):
    return (
        "import os\ntry:\n    open(%r, 'w').write('x')\n    print('wrote')\n"
        "except OSError as e:\n    print('denied', e.errno)\n" % path
    )


SNIP_NET = (
    "import socket\ndef go(a, p):\n    try:\n        socket.create_connection((a, p), timeout=5).close()\n"
    "        return 'reached'\n    except OSError as e:\n        return 'denied %s' % e.errno\n"
    "srv = socket.socket()\nsrv.bind(('127.0.0.1', 0))\nsrv.listen(1)\n"
    "print('other', go('10.99.0.9', 8444))\nprint('loop', go('127.0.0.1', srv.getsockname()[1]))\n"
)
SNIP_CLOCK = (
    "import ctypes\nlibc = ctypes.CDLL(None, use_errno=True)\n"
    "libc.adjtimex.argtypes = [ctypes.c_void_p]\nlibc.adjtimex.restype = ctypes.c_int\n"
    "libc.clock_settime.argtypes = [ctypes.c_int, ctypes.c_void_p]\nlibc.clock_settime.restype = ctypes.c_int\n"
    "buf = ctypes.create_string_buffer(256)\nr = libc.adjtimex(buf)\nprint('adjtimex', r, ctypes.get_errno())\n"
    "ctypes.set_errno(0)\nr = libc.clock_settime(0, buf)\nprint('settime', r, ctypes.get_errno())\n"
)
PROBE = (
    "import socket\ntry:\n    s = socket.create_connection(('127.0.0.1', 8080), timeout=5)\n"
    "    s.sendall(b'GET / HTTP/1.0\\r\\n\\r\\n')\n    print('connected', s.recv(32)[:16])\n    s.close()\n"
    "except OSError as e:\n    print('denied', e.errno)\n"
)


def probe_as(user):
    argv = ["/usr/bin/python3", "-I", "-B", "-c", PROBE]
    return run(argv, 20) if user == "root" else as_user(user, argv, 20)


def last_ack():
    found = []
    for f in ("/proc/net/tcp", "/proc/net/tcp6"):
        try:
            rows = open(f).read().splitlines()[1:]
        except OSError:
            continue
        found += [p[1] for p in (r.split() for r in rows) if p[3] == "09" and p[1].split(":")[1].upper() == "1F90"]
    return found


def house_cmd(cmd, user="root", stdin=b"no\n", timeout=60, extra=None):
    if extra is None and cmd == "book-from-backup":
        extra = book_paths()[0]
    argv = [HOUSE, cmd, str(SETTINGS)] + ([str(extra)] if extra is not None else [])
    return run(argv, timeout, stdin) if user == "root" else as_user(user, argv, timeout, stdin)


def refused_sweep():
    before = hash_state()
    STATE["hash_before"] = before
    seen, ok = [], True
    for cmd in CMDS:
        for user in ("root", "hue-reader", "nobody"):
            rc, out = house_cmd(cmd, user)
            ok = ok and rc != 0 and (user != "root" or REFUSAL in out)
            seen.append("%s@%s rc=%d" % (cmd, user, rc))
    same = before == hash_state()
    return ok and same, "; ".join(seen) + ("; disk unchanged" if same else "; disk CHANGED")


def t_unit_disks():
    """The unit names both files of the book with RequiresMountsFor."""
    line = next((l for l in HOUSE_U.read_text().splitlines() if l.startswith("RequiresMountsFor=")), "")
    paths = line.split("=", 1)[1].split() if "=" in line else []
    return "/var/lib/house" in paths and LAST in paths, line.strip() or "no RequiresMountsFor line"


def t_ports():
    """On 127.0.0.1:8080 root and the user caddy connect, the reader and an ordinary user do not."""
    if not user_exists("caddy"):
        return False, "no user caddy on this machine"
    ok, seen = True, []
    for user, want in (("root", "connected"), ("caddy", "connected"), ("hue-reader", "denied"), ("nobody", "denied")):
        rc, out = probe_as(user)
        ok = ok and out.startswith(want)
        seen.append("%s:%s" % (user, out.split()[0] if out else "rc=%d" % rc))
    return ok, "; ".join(seen)


def t_no_last_ack():
    """When the client closes first, nothing on port 8080 is left in LAST_ACK two seconds later."""
    address = json.loads(SETTINGS.read_text())["address"]
    body = (
        "POST /api/door/v1/ask HTTP/1.1\r\nHost: h\r\nOrigin: "
        + address
        + "\r\nContent-Type: application/json\r\nContent-Length: 2\r\n\r\n{}"
    ).encode()
    for mode in ("bare", "answered"):
        s = socket.create_connection(("127.0.0.1", 8080), timeout=10)
        if mode == "answered":
            s.sendall(body)
            s.settimeout(10)
            try:
                s.recv(4096)
            except OSError:
                pass
        s.close()
        time.sleep(2)
        if last_ack():
            return False, "%s close left %s" % (mode, last_ack())
    return True, "no state 09 on port 8080 after both closes"


def t_reader_closed():
    """In the closed system of the reader the book, the machine folder and writes into /run/house are refused."""
    checks = [
        (snip_list("/var/lib/house"), ["denied"]),
        (snip_list("/run/house-machine"), ["denied"]),
        (snip_write("/run/house/probe"), ["denied"]),
    ]
    return sandbox_all(READER_U, checks)


def t_house_files():
    """In the closed system of the house the bridge folder cannot be read and /etc/house cannot be written."""
    checks = [(snip_list("/etc/hue-reader/bridge"), ["denied"]), (snip_write("/etc/house/probe"), ["denied"])]
    return sandbox_all(HOUSE_U, checks)


def t_closed_net():
    """Root reaches another address where somebody answers. The house and the reader without its bridge do not."""
    place = [OTHER + "/32", "dev", "lo"]
    asks = ["/usr/bin/python3", "-I", "-B", "-c", SNIP_NET]
    run(["/usr/sbin/ip", "address", "add", *place], 15)
    try:
        with running_program(["/usr/bin/python3", "-I", "-B", "-m", "http.server", "--bind", OTHER, "8444"]):
            root = ""
            for _ in range(20):
                root = run(asks, 20)[1]
                if "other reached" in root:
                    break
                time.sleep(0.5)
            house, seen = sandbox_all(HOUSE_U, [(SNIP_NET, ["other denied", "loop reached"])])
            reader, more = sandbox_all(READER_U, [(SNIP_NET, ["other denied"])])
            again = run(asks, 20)[1]
    finally:
        run(["/usr/sbin/ip", "address", "del", *place], 15)
    gone = OTHER not in run(["/usr/sbin/ip", "address", "show", "dev", "lo"], 15)[1]
    ok = "other reached" in root and house and reader and "other reached" in again and gone
    saw = [text.split("\n")[0] for text in (root, again)]
    return ok, "root %s | house %s | reader %s | root again %s | address gone %s" % (saw[0], seen, more, saw[1], gone)


def t_house_clock():
    """In the closed system of the house the clock can be asked but not set."""
    rc, out = in_sandbox(HOUSE_U, SNIP_CLOCK)
    vals = dict(l.split()[:2] for l in out.splitlines() if len(l.split()) >= 2)
    clock = vals.get("settime") == "-1" and vals.get("adjtimex", "-1").isdigit() and int(vals["adjtimex"]) >= 0
    return clock, out.replace("\n", " | ") or "rc=%d" % rc


def t_owner_refused():
    """Root, the reader and an ordinary user are refused the commands of the owner, house up or down."""
    first = refused_sweep()
    ensure_down()
    second = refused_sweep()
    return first[0] and second[0], "running: %s | down: %s" % (first[1][:160], second[1][:160])


def t_fake_socket():
    """A listener at the machine socket gets no byte while the house is down, and the book stays as it was."""
    ensure_down()
    if MACHINE.exists() or MACHINE.is_socket():
        MACHINE.unlink()
    before = hash_state()
    got = []
    srv = socket.socket(socket.AF_UNIX)
    srv.bind("/run/house-machine/machine")
    srv.listen(1)
    srv.settimeout(10)

    def take():
        try:
            conn, _ = srv.accept()
        except OSError:
            return
        conn.settimeout(1)
        end = time.monotonic() + 1
        data = b""
        while time.monotonic() < end:
            try:
                chunk = conn.recv(4096)
            except OSError:
                break
            if not chunk:
                break
            data += chunk
        got.append(data)
        conn.close()

    th = threading.Thread(target=take, daemon=True)
    th.start()
    try:
        rc, out = house_cmd("first", "house", b"yes\n", 90)
    finally:
        th.join(15)
        srv.close()
        if MACHINE.exists():
            MACHINE.unlink()
    data = b"".join(got)
    same = before == hash_state()
    saw = "rc=%d out=%s got=%r" % (rc, out.strip()[:60], data[:20])
    if not same:
        saw += " disk CHANGED"
    return rc == 1 and not data and same, saw


def t_disk_away():
    """The renamed-away disk file blocks the start and the empty folder stays empty; the old name brings it back."""
    ensure_down()
    if run(["/usr/bin/findmnt", "-n", "-o", "TARGET", "--target", LAST], 15)[1].strip() != LAST:
        return False, "no own mount at " + LAST
    src = run(["/usr/bin/findmnt", "-n", "-o", "SOURCE", "--target", LAST], 15)[1].strip()
    backing = ""
    if src.startswith("/dev/loop"):
        backing = Path("/sys/block/%s/loop/backing_file" % src.rsplit("/", 1)[1]).read_text().strip()
    if backing != DISK:
        return False, "the second disk is %s, not the file %s" % (backing or src, DISK)
    run(["/usr/bin/umount", LAST], 30)
    run(["/usr/sbin/losetup", "-d", src], 30)
    away = DISK + ".away"
    os.rename(DISK, away)
    try:
        rc, out = ctl("start", "house.service", timeout=150)
        blocked = rc != 0 and active("house.service") != "active"
        empty = not any(Path(LAST).iterdir())
    finally:
        os.rename(away, DISK)
        ctl("reset-failed", "house.service", timeout=30)
    up = ensure_up()
    if not up:
        run(["/usr/bin/mount", "-o", "loop", DISK, LAST], 30)
        up = ensure_up()
    saw = "start rc=%d active=%s empty=%s; back active=%s" % (rc, active("house.service"), empty, up)
    return blocked and empty and up, saw


def t_owner_works():
    """For house the owner commands work: yes is heard while it is down, first shows the link while it runs."""
    pw = pwd.getpwnam("house")
    book = Path(book_paths()[0])
    copy = Path(str(book) + ".copy")
    copy.write_bytes(book.read_bytes())
    os.chown(copy, pw.pw_uid, pw.pw_gid)
    ok, seen = True, []
    try:
        ok = ensure_down()
        for cmd in ("the-clock-is-right", "book-from-backup"):
            rc, out = house_cmd(cmd, "house", b"yes\n", 90, str(copy) if cmd == "book-from-backup" else None)
            ok = ok and rc == 0
            seen.append("%s rc=%d" % (cmd, rc))
        rc, out = house_cmd("owner-again", "house", b"yes\n", 90)
        ok = ok and rc == 1 and REFUSAL not in out
        seen.append("owner-again rc=%d out=%s" % (rc, out.strip().replace("\n", " | ")[:60]))
        ok = ok and ensure_up()
        rc, out = probe_as("root")
        ok = ok and out.startswith("connected")
        seen.append("probe %s" % (out.split()[0] if out else "rc=%d" % rc))
        rc, out = house_cmd("first", "house", b"yes\n", 90)
        link = "https://home.example.com/"
        ok = ok and rc == 0 and link in out
        seen.append("first rc=%d link=%s" % (rc, link in out))
    finally:
        copy.unlink(missing_ok=True)
    return ok, "; ".join(seen)


def comes_back(old):
    """Whether the house runs again as another process. Right after a kill systemd still names the old one."""
    end = time.monotonic() + 60
    while time.monotonic() < end:
        if mainpid("house.service") not in (0, old) and active("house.service") == "active":
            return True
        time.sleep(0.5)
    return False


def t_kill_nine():
    """Ten kill -9 bring the house back each time and the book stays whole; reset-failed keeps the start count low. Each
    start writes the book once, so its number grows by one, and nothing else in it changes."""
    ensure_up()
    probe_as("root")  # A house that answers has written already.
    number, *rest = waits_for_book()
    seen, ok = [], True
    for i in range(10):
        pid = mainpid("house.service")
        if pid <= 0:
            return False, "no MainPID before kill %d" % (i + 1)
        run(["/usr/bin/kill", "-9", str(pid)], 10)
        if not comes_back(pid):
            return False, "no return after kill %d, active=%s" % (i + 1, active("house.service"))
        ctl("reset-failed", "house.service", timeout=30)
        try:
            whole = waits_for_book((number + i + 1, *rest)) is not None
        except (OSError, ValueError):
            whole = False
        ok = ok and whole
        seen.append("kill %d back, book %s" % (i + 1, "whole" if whole else "CHANGED"))
    return ok, "; ".join(seen)


def said_down(since):
    """How often the alarm unit has said that the house stays down."""
    argv = ["/usr/bin/journalctl", "-b", "--no-pager", "--since", since, "-p", "crit", "-t", "house-down", "-o", "cat"]
    return run(argv, 60)[1].splitlines().count("house stays down.")


def t_wrong_settings():
    """A house with wrong settings ends again and again, and only when it stays down one crit line says so."""
    original = SETTINGS.read_bytes()
    STATE["settings_original"] = original
    s = json.loads(original)
    s["port"] = 70000
    SETTINGS.write_text(json.dumps(s))
    mark = time.strftime("%Y-%m-%d %H:%M:%S")
    ctl("reset-failed", "house.service", timeout=30)
    ctl("restart", "house.service", timeout=90)
    time.sleep(12)
    early = said_down(mark)
    down = wait_state("house.service", "failed", 150)
    time.sleep(2)
    lines = said_down(mark)
    SETTINGS.write_bytes(original)
    ctl("reset-failed", "house.service", timeout=30)
    up = ensure_up()
    ok = down and early == 0 and lines == 1 and up
    return ok, "down=%s, crit lines while it tries=%d, at the end=%d, up=%s" % (down, early, lines, up)


def t_runs_again():
    """After everything the house runs as before, with the disk back and the settings restored."""
    up = active("house.service") == "active"
    rc, out = probe_as("root")
    disk = run(["/usr/bin/findmnt", "-n", "-o", "TARGET", "--target", LAST], 15)[1].strip() == LAST
    settings = SETTINGS.read_bytes() == STATE.get("settings_original", SETTINGS.read_bytes())
    ok = up and out.startswith("connected") and disk and settings
    return ok, "house=%s probe=%s disk=%s settings=%s" % (up, out.split()[0] if out else "rc=%d" % rc, disk, settings)


TRIALS = [
    ("unit-names-two-disks", t_unit_disks),
    ("port-8080-root-and-caddy-only", t_ports),
    ("no-last-ack", t_no_last_ack),
    ("reader-closed", t_reader_closed),
    ("house-closed-files", t_house_files),
    ("closed-net", t_closed_net),
    ("house-closed-clock", t_house_clock),
    ("owner-commands-refused", t_owner_refused),
    ("fake-machine-socket", t_fake_socket),
    ("second-disk-blocks-start", t_disk_away),
    ("owner-commands-work-for-house", t_owner_works),
    ("kill-nine-ten-times", t_kill_nine),
    ("wrong-settings-stays-down", t_wrong_settings),
    ("house-runs-again", t_runs_again),
]


def main():
    if os.geteuid() != 0:
        print("no root: this check runs with sudo")
        return 1
    if not Path("/run/house-trial").is_file():
        print("no start: deploy/check/on_a_machine.py has not set up this machine, and this program breaks things")
        return 1
    if not Path(HOUSE).is_file() or not user_exists("house"):
        print("no %s or no user house: refusing to run" % HOUSE)
        return 1
    bad = 0
    try:
        for name, fn in TRIALS:
            try:
                ok, saw = fn()
            except Exception as e:
                ok, saw = False, "error %r" % e
            print("%s %s" % ("ok" if ok else "no", name))
            print("    saw: %s" % saw)
            bad += not ok
    finally:
        if STATE.get("settings_original") and SETTINGS.read_bytes() != STATE["settings_original"]:
            SETTINGS.write_bytes(STATE["settings_original"])
        ctl("reset-failed", "house.service", timeout=30)
        ensure_up()
    print("done: %d of %d trials failed" % (bad, len(TRIALS)))
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
