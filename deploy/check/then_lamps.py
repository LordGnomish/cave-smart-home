"""A lamp of a played Hue bridge gets onto the screen: both real programs, Caddy, and a person who is signed in."""

import hashlib
import http.client
import json
import os
import pwd
import secrets
import shutil
import socket
import ssl
import stat
import string
import sys
import tempfile
import threading
import time
from contextlib import ExitStack

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
sys.path.insert(0, ROOT)
from security.run_program import run_program, running_program

NAME = "home.example.com"
IDS = ["lamp-1", "lamp-2", "lamp-3", "lamp-4"]
UUID = "a0000000-0000-4000-8000-000000000"
BRIDGE = "10.99.0.1"
READER = "/etc/hue-reader/bridge"
DROPIN = "/etc/systemd/system/hue-reader.service.d/bridge.conf"
SETTINGS = "/etc/house/settings.json"
LAMPS = "/etc/house/lamps.json"
HOME = "/etc/house/home.json"
RESULTS = []
HEADERS = {}
TLS = None


def run(command):
    return run_program(command, timeout=20, check=True, capture_output=True)


def certificates(folder, prefix=""):
    def path(name):
        return os.path.join(folder, prefix + name)

    run(
        [
            "/usr/bin/openssl",
            "req",
            "-x509",
            "-newkey",
            "ec",
            "-pkeyopt",
            "ec_paramgen_curve:P-256",
            "-nodes",
            "-days",
            "2",
            "-subj",
            "/CN=root-bridge",
            "-addext",
            "basicConstraints=critical,CA:TRUE",
            "-keyout",
            path("ca.key"),
            "-out",
            path("ca.pem"),
        ]
    )
    run(
        [
            "/usr/bin/openssl",
            "req",
            "-x509",
            "-CA",
            path("ca.pem"),
            "-CAkey",
            path("ca.key"),
            "-newkey",
            "ec",
            "-pkeyopt",
            "ec_paramgen_curve:P-256",
            "-nodes",
            "-days",
            "2",
            "-subj",
            "/CN=ecb5fafffe000001",
            "-addext",
            "basicConstraints=critical,CA:FALSE",
            "-addext",
            "extendedKeyUsage=serverAuth",
            "-keyout",
            path("bridge.key"),
            "-out",
            path("bridge.pem"),
        ]
    )


def start_bridge(stack, folder, prefix=""):
    os.chdir(folder)

    def path(name):
        return os.path.join(folder, prefix + name)

    command = [
        "/usr/bin/openssl",
        "s_server",
        "-accept",
        BRIDGE + ":8443",
        "-cert",
        path("bridge.pem"),
        "-key",
        path("bridge.key"),
        "-HTTP",
        "-quiet",
    ]
    process = stack.enter_context(running_program(command))
    threading.Thread(target=process.stderr.read, daemon=True).start()
    time.sleep(0.4)
    if process.poll() is not None:
        raise RuntimeError("the played bridge exited")
    return process


def write_text(path, text, mode=None):
    with open(path, "w", encoding="utf-8") as file:
        file.write(text)
    if mode is not None:
        os.chmod(path, mode)


def put_answer(folder, name, body):
    head = (
        b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: "
        + str(len(body)).encode("ascii")
        + b"\r\n\r\n"
    )
    path = os.path.join(folder, "clip/v2/resource", name)
    with open(path + ".new", "wb") as file:
        file.write(head + body)
    os.replace(path + ".new", path)


def switch_light(folder):
    source = os.path.join(ROOT, "examples/hue-answers/light.json")
    with open(source, encoding="utf-8") as file:
        data = json.load(file)
    for item in data["data"]:
        if item.get("id") == UUID + "003":
            item["on"]["on"] = True
    put_answer(folder, "light", json.dumps(data).encode())


def write_book(settings, session):
    now = int(time.time() * 1000)
    person = {
        "id": "ada",
        "name": "Ada",
        "handle": "A" * 20 + "1A",
        "owner": True,
        "rooms": None,
        "keys": [{"id": "key1", "made": 0, "passkey": "{}"}],
    }
    login = {
        "mark": hashlib.sha256(session.encode("ascii")).hexdigest(),
        "person": "ada",
        "key": "key1",
        "began": now - 3_600_000,
        "last_used": now,
        "last_yes": now - 3_600_000,
    }
    text = "1\n" + json.dumps(
        {"form": "house-book-2", "latest": now, "new_owner_key": None, "people": [person], "sessions": [login]}
    )
    book, last = settings["book"], settings["last_book"]
    write_text(book, text)
    stamp = {"number": 1, "sha256": hashlib.sha256(text.encode()).hexdigest()}
    write_text(last, json.dumps({"form": "house-last-book-1", "last": stamp, "next": None}))
    for path in (book, last):
        os.chmod(path, 0o600)
        shutil.chown(path, user="house", group="house")


class Browser(http.client.HTTPConnection):
    """It goes to 127.0.0.1 and asks for the home by its name, as a browser does. Caddy answers no other name."""

    def connect(self):
        self.sock = TLS.wrap_socket(socket.create_connection(("127.0.0.1", 443), self.timeout), server_hostname=NAME)


def values():
    conn = Browser(NAME, timeout=2)
    try:
        word = "".join(secrets.choice(string.ascii_letters + string.digits) for _ in range(22))
        conn.request("GET", "/api/home/v2/values?ask=" + word, headers=HEADERS)
        response = conn.getresponse()
        body = response.read()
        if response.status != 200:
            raise RuntimeError(f"values returned {response.status}: {body!r}")
        data = json.loads(body)
        return {thing["id"]: thing for thing in data["things"]}
    finally:
        conn.close()


def says(state, ident, values, why):
    """This thing has exactly these values, and exactly this word as its `why`."""
    item = state.get(ident, {})
    return "values" in item and item["values"] == values and item.get("why") == why


def expected(state, second_on, why=None):
    """Both lamps as the bridge has said them. When something is gone, the last values stay, and `why` says what it is:
    so `cave-home-2` marks them as old. The third one is a plug and the fourth is not there, so they never have any."""
    return (
        says(state, "lamp-1", {"on": True, "brightness": 100}, why)
        and says(state, "lamp-2", {"on": second_on, "brightness": 42.5}, why)
        and says(state, "lamp-3", None, why or "unfit")
        and says(state, "lamp-4", None, why or "silent")
    )


def empty(state):
    return all(says(state, ident, None, "unseen") or says(state, ident, None, "silent") for ident in IDS)


def poll(seconds, good):
    end = time.monotonic() + seconds
    seen = "no answer"
    while True:
        try:
            seen = values()
            if good(seen):
                return True, seen
        except Exception as error:
            seen = f"{type(error).__name__}: {error}"
        left = end - time.monotonic()
        if left <= 0:
            return False, seen
        time.sleep(min(0.5, left))


def report(name, result):
    ok, seen = result
    RESULTS.append(ok)
    print(("ok " if ok else "no ") + name + ("" if ok else " " + str(seen)), flush=True)


def change_trial(folder):
    conn = None
    try:
        conn = Browser(NAME, timeout=10)
        conn.request("GET", "/api/home/v2/changes", headers=HEADERS)
        response = conn.getresponse()
        if response.status != 200:
            raise RuntimeError(f"changes returned {response.status}")
        switch_light(folder)
        end = time.monotonic() + 8
        event, seen = "", None
        while seen is None and time.monotonic() < end:
            conn.sock.settimeout(max(0.1, end - time.monotonic()))
            line = response.readline()
            if not line:
                raise RuntimeError("changes closed")
            text = line.decode().strip()
            if text.startswith("event:"):
                event = text[6:].strip()
            if text.startswith("data:") and event == "changed":
                seen = json.loads(text[5:].strip())
        if seen != {"rooms": ["room-2"]}:
            return False, {"event": seen}
        ok, state = poll(max(0, end - time.monotonic()), lambda s: expected(s, True))
        return ok, {"event": seen, "values": state}
    except Exception as error:
        return False, f"{type(error).__name__}: {error}"
    finally:
        if conn is not None:
            conn.close()


def read_text(path):
    with open(path, encoding="utf-8") as file:
        return file.read()


def as_it_is(path):
    """What a file says, whose it is, and who may do what with it."""
    found = os.stat(path)
    return read_text(path), found.st_uid, found.st_gid, found.st_mode & 0o777


def empty_folder_of_the_reader():
    """house.tmpfiles makes it on every machine: an ordinary folder that belongs to the reader alone. Without a bridge
    it is empty. Gives back what lies in it, or that it is another one."""
    found, reader = os.lstat(READER), pwd.getpwnam("hue-reader")
    is_right = stat.S_ISDIR(found.st_mode) and stat.S_IMODE(found.st_mode) == 0o700
    is_right = is_right and (found.st_uid, found.st_gid) == (reader.pw_uid, reader.pw_gid)
    return os.listdir(READER) if is_right else [f"{READER} is another one"]


def what_was_there():
    """The files that this trial writes over. What it makes anew must not be there yet, because it takes that away."""
    there = [path for path in (HOME, os.path.dirname(DROPIN)) if os.path.lexists(path)] + empty_folder_of_the_reader()
    if there:
        raise ValueError(f"these are there already: {there}")
    settings = json.loads(read_text(SETTINGS))
    return {path: as_it_is(path) for path in (SETTINGS, LAMPS, settings["book"], settings["last_book"])}


def takes_away(folder, kept):
    """What only this trial has brought: the reader with its false key, its place in the settings, its exception, the
    person in the book, the address, and the folder."""
    os.chdir("/")
    run(["/usr/bin/systemctl", "stop", "hue-reader.service", "house.service"])
    for path, (text, user, group, mode) in kept.items():
        write_text(path, text, mode)
        os.chown(path, user, group)
    if os.path.exists(HOME):
        os.unlink(HOME)
    for path in (folder, os.path.dirname(DROPIN)):
        shutil.rmtree(path, ignore_errors=True)
    for name in os.listdir(READER):
        os.unlink(os.path.join(READER, name))
    run(["/usr/bin/systemctl", "daemon-reload"])
    run(["/usr/sbin/ip", "address", "del", BRIDGE + "/32", "dev", "lo"])
    network = run(["/usr/sbin/ip", "address"]).stdout + run(["/usr/bin/ss", "-Hltn"]).stdout
    left = [path for path in (folder, HOME, os.path.dirname(DROPIN)) if os.path.lexists(path)]
    left += empty_folder_of_the_reader()
    left += [word for word in (BRIDGE, ":8443") if word.encode() in network]
    left += [path for path, was in kept.items() if as_it_is(path) != was]
    return not left, left


def trial():
    kept = what_was_there()
    folder = tempfile.mkdtemp(prefix="then-lamps-")
    run(["/usr/sbin/ip", "address", "add", BRIDGE + "/32", "dev", "lo"])
    try:
        lamps(folder)
    finally:
        report("nothing-left", takes_away(folder, kept))
    return 0 if len(RESULTS) == 7 and all(RESULTS) else 1


def lamps(folder):
    global TLS, HEADERS
    certificates(folder)
    certificates(folder, "false-")
    TLS = ssl.create_default_context(cafile="/etc/caddy/home.crt")
    session = secrets.token_urlsafe(32)
    HEADERS = {
        "Host": NAME,
        "Origin": "https://" + NAME,
        "Sec-Fetch-Site": "same-origin",
        "Cookie": "__Host-cave=" + session,
    }
    with open(os.path.join(folder, "ca.pem"), encoding="utf-8") as file:
        ca = file.read()
    files = {
        "ca.pem": ca,
        "ca.sha256": hashlib.sha256(ssl.PEM_cert_to_DER_cert(ca)).hexdigest(),
        "binding.json": json.dumps({"ip": BRIDGE, "port": 8443, "bridge_id": "ecb5fafffe000001"}),
        "app.key": "trial",
    }
    for name, text in files.items():
        path = os.path.join(READER, name)
        write_text(path, text, 0o600)
        shutil.chown(path, user="hue-reader", group="hue-reader")
    resources = os.path.join(folder, "clip/v2/resource")
    os.makedirs(resources)
    for name in ("light", "device", "room", "zigbee_connectivity"):
        with open(os.path.join(ROOT, "examples/hue-answers", name + ".json"), "rb") as file:
            put_answer(folder, name, file.read())
    run(["/usr/bin/systemctl", "stop", "house.service"])
    settings = json.loads(read_text(SETTINGS))
    settings.update(home=HOME, socket="/run/house/readers", readers=[{"user": 491, "things": IDS}])
    write_text(SETTINGS, json.dumps(settings))
    things, mapping = [], []
    for number, room, name, end in [
        (1, "room-1", "Ceiling", "001"),
        (2, "room-2", "Hall", "003"),
        (3, "room-1", "Plug", "005"),
        (4, "room-1", "Missing", "099"),
    ]:
        things.append(
            {"id": f"lamp-{number}", "room": room, "kind": "lamp", "name": name, "dim_from": 1, "dim_step": 1}
        )
        mapping.append({"thing": f"lamp-{number}", "lamp": UUID + end})
    home = {
        "site": "site-1",
        "rooms": [{"id": "room-1", "name": "Kitchen"}, {"id": "room-2", "name": "Hall"}],
        "things": things,
    }
    write_text(HOME, json.dumps(home), 0o644)
    write_text(LAMPS, json.dumps({"things": mapping}), 0o644)
    write_book(settings, session)
    os.makedirs(os.path.dirname(DROPIN), exist_ok=True)
    write_text(DROPIN, f"[Service]\nIPAddressAllow={BRIDGE}\n", 0o644)
    run(["/usr/bin/systemctl", "daemon-reload"])
    for unit in ("house.service", "hue-reader.service"):
        # A service that never ran is not known, and nothing of it can be reset.
        if run(["/usr/bin/systemctl", "show", "--property=ActiveState", "--value", unit]).stdout.strip() == b"failed":
            run(["/usr/bin/systemctl", "reset-failed", unit])
    with ExitStack() as stack:
        bridge = start_bridge(stack, folder, "false-")
        run(["/usr/bin/systemctl", "restart", "house.service", "hue-reader.service"])
        ok, seen = poll(15, empty)
        began = time.monotonic()
        while ok and time.monotonic() - began < 10:
            time.sleep(0.5)
            try:
                seen = values()
                ok = empty(seen)
            except Exception as error:
                ok, seen = False, f"{type(error).__name__}: {error}"
        report("false-bridge", (ok, seen))
        bridge.kill()
        bridge.wait(timeout=5)
        bridge = start_bridge(stack, folder)
        run(["/usr/bin/systemctl", "restart", "hue-reader.service"])
        report("initial-values", poll(15, lambda s: expected(s, False)))
        report("room-change", change_trial(folder))
        bridge.kill()
        bridge.wait(timeout=5)
        down = poll(25, lambda s: expected(s, True, "silent"))
        bridge = start_bridge(stack, folder)
        up = poll(45, lambda s: expected(s, True))
        report("bridge-loss", (down[0] and up[0], {"gone": down[1], "returned": up[1]}))
        run(["/usr/bin/systemctl", "kill", "--signal=KILL", "hue-reader.service"])
        down = poll(5, lambda s: expected(s, True, "apart"))
        up = poll(50, lambda s: expected(s, True))
        report("reader-loss", (down[0] and up[0], {"killed": down[1], "returned": up[1]}))
        run(["/usr/bin/systemctl", "kill", "--signal=KILL", "house.service"])
        report("house-loss", poll(40, lambda s: expected(s, True)))


def main():
    if not os.path.exists("/run/house-trial"):
        print("no /run/house-trial: installation trial marker is missing")
        return 1
    try:
        return trial()
    except Exception as error:
        print(f"no trial {type(error).__name__}: {error}")
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
