"""Do the steps of deploy/README.md on this machine, one trial, and say ok or no for each step."""
import contextlib
import grp
import http.client
import json
import os
from pathlib import Path
import pwd
import shutil
import socket
import sys
import tarfile
import tempfile
import time

ROOT = Path(__file__).resolve().parents[2]
DEPLOY = ROOT / "deploy"
# Only security/run_program.py may start a program.
sys.path.insert(0, str(ROOT))
from security.run_program import run_program

NAME = "1" * 40
SETTINGS = ('{"address": "https://home.example.com", "port": 8080, "book": "/var/lib/house/book.json",'
            ' "last_book": "/var/lib/house-last/book/last.json", "machine": "/run/house-machine/machine",'
            ' "home": "invented"}')
CADDY_UNIT = """[Unit]
[Service]
User=caddy
Group=caddy
ExecStart=/usr/local/bin/caddy run --config /etc/caddy/Caddyfile
AmbientCapabilities=CAP_NET_BIND_SERVICE
CapabilityBoundingSet=CAP_NET_BIND_SERVICE
StateDirectory=caddy
EnvironmentFile=/etc/caddy/house.env
[Install]
WantedBy=multi-user.target
"""

CADDY_VALUES = """HOUSE_NAME=home.example.com
HOUSE_CERTIFICATE=/etc/caddy/home.crt
HOUSE_KEY=/etc/caddy/home.key
"""

class StepError(Exception):
    """One step cannot be done like this."""
def run(command, timeout=60, cwd=None):
    return run_program(command, timeout=timeout, capture_output=True, text=True, check=True, cwd=cwd)
def put(name, target):
    run(["/usr/bin/install", "-D", "-m", "0644", str(DEPLOY / name), target], timeout=30)
def step(name, work):
    try:
        done = work()
    except Exception as error:
        print(f"no {name}", flush=True)
        said = [v for v in (getattr(error, "stdout", None), getattr(error, "stderr", None)) if v]
        text = "\n".join(v.decode("utf-8", "replace") if isinstance(v, bytes) else v for v in said) or str(error)
        for line in text.strip().splitlines()[-12:]:
            print(f"    {line}", flush=True)
        sys.exit(1)
    print(f"ok {name} {done}".rstrip(), flush=True)
def pack(archive, files):
    with tarfile.open(archive, "w:gz") as tar:
        for path, name in files:
            tar.add(path, arcname=name)
def is_ours(place, port):
    """Whether somebody who listens there is in the way of the house or of Caddy. Another loopback address is not."""
    return port in ("80", "443", "8080") and (place == "127.0.0.1" or not place.startswith("127."))
def preamble():
    listeners = run(["/usr/bin/ss", "-H", "-l", "-n", "-t", "-p"], timeout=30).stdout.splitlines()
    taken = [line for line in listeners if is_ours(*line.split()[3].rsplit(":", 1))]
    if taken:
        raise StepError("somebody else listens there already: " + " | ".join(taken))
    if not Path("/usr/local/bin/caddy").is_file() or not Path("/usr/sbin/nft").is_file():
        raise StepError("caddy at /usr/local/bin/caddy or nft is not on the machine")
    run(["/usr/bin/install", "-d", "/var/lib/house", "/var/lib/house-last"], timeout=30)
    disk = Path("/var/lib/house-last.disk")
    with open(disk, "wb") as handle:
        handle.truncate(64 * 1024 * 1024)
    run(["/usr/sbin/mkfs.ext4", "-q", "-F", str(disk)], timeout=120)
    with open("/etc/fstab", "a", encoding="utf-8") as table:
        table.write(f"\n{disk} /var/lib/house-last ext4 defaults,loop 0 0\n")
    run(["/usr/bin/systemctl", "daemon-reload"], timeout=60)
    run(["/usr/bin/mount", "/var/lib/house-last"], timeout=120)
    run(["/usr/bin/findmnt", "/var/lib/house-last"], timeout=30)
    # The trials that follow stop and break things, so they begin only where this file is.
    Path("/run/house-trial").write_text("This machine is thrown away after the trial.\n")
    return "both disks, caddy and nft are there"
def make_certificate(tmp):
    run(["/usr/bin/openssl", "req", "-x509", "-newkey", "rsa:2048", "-nodes", "-days", "2", "-subj",
         "/CN=home.example.com", "-addext", "subjectAltName=DNS:home.example.com",
         "-keyout", str(tmp / "home.key"), "-out", str(tmp / "home.crt")], timeout=60)
    return f"for home.example.com, in {tmp}"
def take_version(tmp, folder, sums):
    """Both archives as they go out, with the checksums out of version.json. put compares them once more."""
    parts = json.loads((folder / "version.json").read_text())["parts"]
    for name in ("programs", "panel"):
        shutil.copyfile(folder / f"{name}.tar.gz", tmp / f"{name}.tar.gz")
        sums[f"{name}.tar.gz"] = parts[name]["sha256"]
    return f"out of {folder}, with the checksums of its version.json"
def make_things(tmp, house, reader, sums):
    panel = tmp / "panel"
    (panel / "_app" / "immutable").mkdir(parents=True)
    for path, word in (("index.html", "front"), ("new.html", "new"), ("_app/immutable/first.js", "first")):
        (panel / path).write_text(word + "\n")
    pack(tmp / "programs.tar.gz", [(house, "house"), (reader, "hue-reader")])
    pack(tmp / "panel.tar.gz", [(panel / p, p) for p in ("index.html", "new.html", "_app/immutable/first.js")])
    for name in ("programs.tar.gz", "panel.tar.gz"):
        sums[name] = run(["/usr/bin/sha256sum", str(tmp / name)], timeout=30).stdout.split()[0]
    return f"made in {tmp}, with a panel of their own"
def sysusers():
    put("house.sysusers", "/etc/sysusers.d/house.conf")
    run(["/usr/bin/systemd-sysusers"], timeout=120)
    users = "house", "hue-reader", "house-looks"
    uids = [run(["/usr/bin/id", "-u", who], timeout=30).stdout.strip() for who in users]
    gid = run(["/usr/bin/getent", "group", "house-readers"], timeout=30).stdout.split(":")[2]
    if uids + [gid] != ["490", "491", "492", "480"]:
        raise StepError(f"the ids are {uids + [gid]}")
    return "house 490, hue-reader 491, house-looks 492, house-readers 480"
def write_settings():
    run(["/usr/bin/install", "-d", "/etc/house", "/etc/hue-reader"], timeout=30)
    Path("/etc/house/settings.json").write_text(SETTINGS + "\n")
    return "/etc/house/settings.json written"
def write_lamps():
    Path("/etc/house/lamps.json").write_text("{}\n")
    return "/etc/house/lamps.json is {}"
def tmpfiles():
    put("house.tmpfiles", "/etc/tmpfiles.d/house.conf")
    run(["/usr/bin/systemd-tmpfiles", "--create"], timeout=120)
    info = os.stat("/etc/house/settings.json")
    if info.st_mode & 0o777 != 0o640:
        raise StepError("settings.json is not 0640 after tmpfiles")
    return "tmpfiles applied, settings.json is 0640"
def services():
    files = sorted(DEPLOY.glob("*.service"))
    for path in files:
        run(["/usr/bin/install", "-D", "-m", "0644", str(path), f"/etc/systemd/system/{path.name}"], timeout=30)
    run(["/usr/bin/install", "-m", "0644", str(DEPLOY / "house-look.timer"), "/etc/systemd/system/"], timeout=30)
    parts = "by_key", "house_look", "house_release", "kept", "left", "loaded", "offered", "parcel", "signed", "version"
    for path in (*(f"deploy/{name}.py" for name in parts), "security/run_program.py"):
        run(["/usr/bin/install", "-D", "-m", "0644", str(ROOT / path), f"/usr/local/lib/house/{path}"], timeout=30)
    run(["/usr/bin/systemctl", "daemon-reload"], timeout=60)
    run(["/usr/bin/systemctl", "enable", "house.service", "house-look.timer"], timeout=60)
    return f"{len(files)} service files, one timer and the programs installed, house enabled"
def caddy_unit():
    try:
        pwd.getpwnam("caddy")
    except KeyError:
        run(["/usr/sbin/useradd", "--system", "--no-create-home", "--shell", "/usr/sbin/nologin", "caddy"], timeout=30)
    Path("/etc/systemd/system/caddy.service").write_text(CADDY_UNIT)
    run(["/usr/bin/systemctl", "daemon-reload"], timeout=60)
    run(["/usr/bin/systemctl", "enable", "caddy.service"], timeout=60)
    return "user caddy without a shell, caddy.service written and enabled"
def nftables_rules():
    put("house.nft", "/etc/nftables/house.nft")
    conf = Path("/etc/nftables.conf")
    line = 'include "/etc/nftables/house.nft"\n'
    if line not in (text := conf.read_text() if conf.exists() else ""):
        conf.write_text(text + line)
    run(["/usr/sbin/nft", "-f", "/etc/nftables/house.nft"], timeout=60)
    run(["/usr/bin/systemctl", "enable", "nftables"], timeout=60)
    return "house.nft loaded and included, nftables enabled"
def caddy_files(tmp):
    # Some machines of GitHub have a program of their own at 127.0.0.2, port 443. So here Caddy takes only 127.0.0.1.
    first, rest = (DEPLOY / "Caddyfile").read_text().split("    admin off\n")
    Path("/etc/caddy").mkdir(exist_ok=True)
    Path("/etc/caddy/Caddyfile").write_text(first + "    admin off\n    default_bind 127.0.0.1\n" + rest)
    Path("/etc/caddy/house.env").write_text(CADDY_VALUES)
    gid = grp.getgrnam("caddy").gr_gid
    for name, mode in (("home.crt", "644"), ("home.key", "640")):
        run(["/usr/bin/install", "-m", mode, str(tmp / name), f"/etc/caddy/{name}"], timeout=30)
        os.chown(f"/etc/caddy/{name}", 0, gid)
    run(["/usr/bin/systemctl", "start", "caddy.service"], timeout=60)
    return "Caddyfile with one line more, home.crt 0644 and home.key 0640 root:caddy, caddy started"
def the_book():
    run(["/usr/bin/sudo", "-u", "house", "/opt/house/now/house", "first", "/etc/house/settings.json"], timeout=120)
    if not Path("/var/lib/house/book.json").is_file():
        raise StepError("no book at /var/lib/house/book.json")
    run(["/usr/bin/systemctl", "start", "house.service"], timeout=120)
    run(["/usr/local/bin/caddy", "validate", "--envfile", "/etc/caddy/house.env",
         "--config", "/etc/caddy/Caddyfile"], timeout=60)
    run(["/usr/bin/systemctl", "restart", "caddy.service"], timeout=60)
    return "the book is made, the house started, caddy validated and restarted"
def release(tmp, sums):
    args = [str(tmp / "programs.tar.gz"), sums["programs.tar.gz"], str(tmp / "panel.tar.gz"), sums["panel.tar.gz"]]
    result = run_program(["/usr/bin/python3", "/usr/local/lib/house/deploy/house_release.py", "put", NAME] + args,
                         timeout=300, text=True, capture_output=True, cwd=str(ROOT))
    output = result.stdout + result.stderr
    commands = (
        "sudo -u house /opt/house/now/house first /etc/house/settings.json",
        "systemctl start house.service.",
    )
    if result.returncode != 1 or any(command not in output for command in commands):
        raise StepError("the first put did not end with 1 and name both commands")
    return f"release {NAME} put ended with 1 and named both commands"
def the_look():
    """This machine is right now. Two looks see no change, one of them later, and the service of the look runs too."""
    look = ["/usr/bin/python3", "-I", "-B", "/usr/local/lib/house/deploy/house_look.py"]
    Path("/etc/house/owner.list").write_text("house/settings.json\nhouse/lamps.json\nhouse/home.json\ncaddy/\n")
    run([*look, "installed"], timeout=120)
    for pause in (0, 20):
        time.sleep(pause)
        said = run([*look, "look"], timeout=120).stdout
        if said != "Everything is as it was left.\n":
            raise StepError(f"the look says: {said}")
    # The service has fewer rights than this program. So what it cannot read is seen only here.
    run(["/usr/bin/systemctl", "start", "house-look.service"], timeout=240)
    run(["/usr/bin/journalctl", "--sync"], timeout=60)
    words = ["/usr/bin/journalctl", "--quiet", "--no-pager", "-u", "house-look.service", "-p", "notice", "-o", "cat"]
    if said := run(words, timeout=60).stdout:
        raise StepError(f"the service of the look says: {said}")
    return "two looks and the service find that everything is as it was left"
def running():
    active = run(["/usr/bin/systemctl", "is-active", "house.service", "caddy.service"], timeout=30).stdout.split()
    if active != ["active", "active"]:
        raise StepError(f"house and caddy are not both active: {active}")
    end = time.monotonic() + 30
    while time.monotonic() < end:
        with contextlib.closing(http.client.HTTPConnection("127.0.0.1", 8080, timeout=5)) as connection:
            with contextlib.suppress(OSError):
                connection.request("GET", "/api/home/v2/names")
                status = connection.getresponse().status
                socket.create_connection(("127.0.0.1", 443), timeout=5).close()
                return f"both are active, the house says {status}, and somebody listens at port 443"
        time.sleep(2)
    raise StepError("nobody answers at 127.0.0.1, port 8080 or port 443")
def main(argv):
    if len(argv) not in (2, 3):
        print("usage: sudo python3 -I deploy/check/on_a_machine.py HOUSE HUE_READER, or FOLDER with a version in it")
        return 2
    if os.geteuid() != 0 or os.path.lexists("/opt/house") or "house" in {e.pw_name for e in pwd.getpwall()}:
        print("no refuse: not root, or /opt/house or the user house is there already")
        return 1
    given = [Path(arg).resolve() for arg in argv[1:]]
    if len(given) == 1 and not (given[0] / "version.json").is_file():
        print("no refuse: there is no version.json in the folder")
        return 2
    if len(given) == 2 and not all(path.is_file() for path in given):
        print("no refuse: the two arguments are not built programs")
        return 2
    both_archives = take_version if len(given) == 1 else make_things
    sums = {}
    with tempfile.TemporaryDirectory(prefix="house-trial-") as name:
        for step_name, work in [
            ("preamble", preamble),
            ("certificate", lambda: make_certificate(Path(name))),
            ("both archives", lambda: both_archives(Path(name), *given, sums)),
            ("1 sysusers", sysusers), ("2 settings", write_settings), ("3 lamps", write_lamps),
            ("4 bridge", lambda: "nothing, no bridge in this trial"),
            ("5 tmpfiles", tmpfiles), ("6 services", services), ("caddy user and unit", caddy_unit),
            ("7 nftables", nftables_rules), ("8 Caddyfile", lambda: caddy_files(Path(name))),
            ("9 bridge address", lambda: "nothing, no bridge address in this trial"),
            ("10 the release", lambda: release(Path(name), sums)),
            ("11 the book", the_book),
            ("house and caddy run", running), ("13 the look", the_look),
        ]:
            step(step_name, work)
    return 0

if __name__ == "__main__":
    sys.exit(main(sys.argv))
