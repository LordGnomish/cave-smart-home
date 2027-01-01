"""A version as it goes out, tried as a whole: both programs, Caddy, and the real panel in a real browser.

together.py FOLDER runs after `on_a_machine.py FOLDER`, as an ordinary user with sudo. Every file of panel.tar.gz has to
come back from Caddy. Then the very first person of the invented home opens his link in Chrome, makes a key, signs in,
goes out and signs in again. He sees every room and a temperature that the house says, and nobody sees a room who is not
signed in. Chrome plays the key. No word of the panel is looked for, because all of them may change.
"""
import base64
import contextlib
import hashlib
import http.client
import json
from pathlib import Path
import re
import socket
import ssl
import sys
import tarfile
import time

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT))
from security.run_program import run_program
from security.run_program import running_program

HOST = "home.example.com"
PORT = 443
CERT = "/etc/caddy/home.crt"
TRIAL = Path("/run/house-trial")
DRIVER = "/usr/local/share/chromedriver-linux64/chromedriver"
DRIVER_PORT = 9515
LINK_COMMAND = ["/usr/bin/sudo", "-u", "house", "/opt/house/now/house", "first", "/etc/house/settings.json"]
WAIT = 20
# A played finger that always says yes.
KEY = {"protocol": "ctap2", "transport": "internal", "hasResidentKey": True, "hasUserVerification": True,
       "isUserConsenting": True, "isUserVerified": True}
SCREEN = "return document.body?.innerText.trim() ?? '';"
# The house is asked from inside of the page, so as the one who is signed in there, and together with the screen.
HOME = """
const ask = (what) => fetch(`/api/home/v2/${what}?ask=${'a'.repeat(22)}`)
  .then((answer) => answer.ok ? answer.json() : {});
return Promise.all([ask('names'), ask('values')]).then(([{rooms = []}, {things = []}]) => [
  rooms.map((room) => room.name), things.map((thing) => thing.values?.temperature).filter(Number.isFinite),
  document.body.innerText]);"""


class Fail(Exception):
    """Something is not as it has to be."""


def step(name, work):
    """Says one line. What stands behind a # may be the secret of the first person, so it is never said."""
    try:
        word, said = "ok", work()
    except Exception as error:
        word, said = "no", error if isinstance(error, Fail) else repr(error)
    print(re.sub(r"#\S+", "#...", f"{word} {name}: {said}"), flush=True)
    return word == "ok"


def fetch(path):
    """What Caddy answers to somebody who knows its certificate."""
    known = ssl.create_default_context(cafile=CERT)
    with contextlib.closing(http.client.HTTPConnection("127.0.0.1", PORT, timeout=WAIT)) as connection:
        line = socket.create_connection(("127.0.0.1", PORT), timeout=WAIT)
        connection.sock = known.wrap_socket(line, server_hostname=HOST)
        connection.request("GET", path, headers={"Host": HOST})
        answer = connection.getresponse()
        return answer.status, answer.headers, answer.read()


def panel_files(folder):
    """Each address at which a file of the panel has to come back, and its bytes."""
    with tarfile.open(folder / "panel.tar.gz") as archive:
        for member in filter(tarfile.TarInfo.isfile, archive.getmembers()):
            data = archive.extractfile(member).read()
            path = "/" + member.name.removeprefix("./")
            yield path, data
            if path.endswith(".html"):
                yield "/" if path == "/index.html" else path.removesuffix(".html"), data


def check_files(folder):
    required = json.loads((ROOT / "contracts/panel-1.json").read_text())["headers"]
    files = list(panel_files(folder))
    if not files:
        raise Fail("panel.tar.gz has no file")
    for path, data in files:
        status, headers, body = fetch(path)
        if status != 200:
            raise Fail(f"{path} gives {status}")
        if body != data:
            raise Fail(f"{path} has other bytes than in the archive")
        for name, value in required.items():
            if headers.get_all(name) != [value]:
                raise Fail(f"{path} comes with {name} {headers.get_all(name)}, and right is once {value!r}")
    return f"each file came back byte for byte, {len(files)} addresses"


def get_link():
    """The link for the very first person. It works once."""
    done = run_program(LINK_COMMAND, timeout=WAIT, input=b"yes\n", capture_output=True)
    said = (done.stdout + done.stderr).decode("utf-8", "replace")
    link = re.search(rf"https://{re.escape(HOST)}(/new#\S+)", said)
    if done.returncode != 0 or not link:
        raise Fail(f"there is no link for the first person, and the house says {said[-300:]!r}")
    return link[1]


def wd(method, path, body=None):
    """One question to the program that drives Chrome (WebDriver)."""
    with contextlib.closing(http.client.HTTPConnection("127.0.0.1", DRIVER_PORT, timeout=WAIT)) as connection:
        connection.request(method, path, json.dumps(body or {}), {"Content-Type": "application/json"})
        value = json.loads(connection.getresponse().read())["value"]
    if isinstance(value, dict) and "error" in value:
        raise Fail(f"the browser cannot do {path.rpartition('/')[2]}: {value['message'].partition(chr(10))[0]}")
    return value


def wait_driver():
    end = time.monotonic() + WAIT
    while time.monotonic() < end:
        with contextlib.suppress(OSError):
            return wd("GET", "/status")
        time.sleep(0.1)
    raise Fail("the program that drives the browser does not answer")


def start_chrome():
    """Chrome takes the certificate of the trial only because it knows its key. Gives back where it is asked."""
    command = ["/usr/bin/openssl", "x509", "-in", CERT, "-pubkey", "-noout"]
    public = run_program(command, timeout=WAIT, capture_output=True, check=True).stdout
    command = ["/usr/bin/openssl", "pkey", "-pubin", "-outform", "der"]
    key = run_program(command, timeout=WAIT, input=public, capture_output=True, check=True).stdout
    words = [
        "--headless=new", "--lang=en", "--no-proxy-server",
        "--no-sandbox",  # The machine is thrown away, and it opens nothing but our own page.
        f"--host-resolver-rules=MAP {HOST}:443 127.0.0.1:{PORT}",
        f"--ignore-certificate-errors-spki-list={base64.b64encode(hashlib.sha256(key).digest()).decode()}",
    ]
    wanted = {"browserName": "chrome", "goog:chromeOptions": {"args": words}, "goog:loggingPrefs": {"browser": "ALL"}}
    return "/session/" + wd("POST", "/session", {"capabilities": {"alwaysMatch": wanted}})["sessionId"]


def js(chrome, script):
    return wd("POST", f"{chrome}/execute/sync", {"script": script, "args": []})


def wait_js(chrome, what, script, is_right=bool):
    """Asks the page again and again, until the script gives back what is right."""
    end = time.monotonic() + WAIT
    while time.monotonic() < end:
        if is_right(found := js(chrome, script)):
            return found
        time.sleep(0.1)
    raise Fail(f"{what} does not come, the last answer is {found!r}, and the screen says {js(chrome, SCREEN)!r}")


def opens(chrome, path):
    """Gives back what stands on the page, as soon as something stands there."""
    wd("POST", f"{chrome}/url", {"url": f"https://{HOST}{path}"})
    return wait_js(chrome, f"a word on {path}", SCREEN)


def touch(chrome, tag, action, body):
    """Writes into the field or presses the button of this page, as soon as that can be done."""
    # It gets a mark, because it may still stand there for a moment when the next page is looked for.
    found = wait_js(chrome, f"the {tag} of a page", f"""
      const found = document.querySelector('{tag}:not([disabled], [data-touched])');
      if (found) found.dataset.touched = '';
      return found;""")
    wd("POST", f"{chrome}/element/{next(iter(found.values()))}/{action}", body)


def is_home(seen):
    """Every room of the house stands on the screen, and one of its temperatures, however the panel rounds a half."""
    rooms, warm, screen = seen
    numbers = [float(number) for number in re.findall(r"-?\d+\.\d", screen)]
    near = [one for one in warm for number in numbers if abs(number - one) < 0.051]
    return rooms and near and all(room in screen for room in rooms)


def sees_home(chrome):
    """Gives back the rooms, as soon as the home is there."""
    wait_js(chrome, "the page /home", "return location.pathname === '/home';")
    return wait_js(chrome, "the home", HOME, is_home)[0]


def complaints(chrome):
    """What the browser has refused, which script has failed, and what has not come."""
    for one in wd("POST", f"{chrome}/se/log", {"type": "browser"}):
        # The panel has no small picture, and the house says 401 to somebody who is not signed in.
        known = rf"https://{re.escape(HOST)}/(favicon\.ico - |api/home/v2/\S+ - .* status of 401 )"
        if one["level"] == "SEVERE" and not re.match(known, one["message"]):
            yield one["message"]


def gets_in_twice(chrome, link):
    """The first person comes in, goes out and comes in again."""
    wd("POST", f"{chrome}/webauthn/authenticator", KEY)
    outside = [opens(chrome, "/home"), opens(chrome, link)]
    touch(chrome, "input", "value", {"text": "Ada"})
    touch(chrome, "button", "click", {})
    touch(chrome, "button", "click", {})
    rooms = sees_home(chrome)
    wd("DELETE", f"{chrome}/cookie")
    outside += [opens(chrome, "/home"), opens(chrome, "/sign-in")]
    touch(chrome, "button", "click", {})
    if (again := sees_home(chrome)) != rooms:
        raise Fail(f"the rooms were {rooms}, and the second time they are {again}")
    if shown := [room for room in rooms if any(room in screen for screen in outside)]:
        raise Fail(f"somebody who is not signed in sees {shown}")
    if bad := list(complaints(chrome)):
        raise Fail(f"the browser complains: {bad[:5]}")
    return f"the first person got in twice and saw {len(rooms)} rooms each time"


def browser():
    with running_program([DRIVER, f"--port={DRIVER_PORT}", "--log-level=OFF"]):
        wait_driver()
        chrome = start_chrome()
        try:
            return gets_in_twice(chrome, get_link())
        finally:
            with contextlib.suppress(Fail, OSError):
                wd("DELETE", chrome)


def main(argv):
    if len(argv) != 2:
        print("no start: the only word is the folder of the version")
        return 1
    if not TRIAL.is_file():
        print(f"no start: {TRIAL} is not there, so on_a_machine.py did not run before")
        return 1
    return 0 if step("files", lambda: check_files(Path(argv[1]))) and step("browser", browser) else 1


if __name__ == "__main__":
    sys.exit(main(sys.argv))
