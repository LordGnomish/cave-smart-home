"""Start the program of the house with the invented home, ask it for 50 seconds as the browsers of two people do, kill
it, start it again, and say what was wrong. It sees the house only from outside, and watch.py judges what comes.

    python3 -B house/check/whole_house.py PROGRAM
    python3 -B house/check/whole_house.py PROGRAM --real-clock
"""
import contextlib
import hashlib
import http.client
import json
import os
from pathlib import Path
import queue
import secrets
import socket
import sys
import tempfile
import threading
import time

from watch import SEES, Watch

# Only security/run_program.py may start a program.
sys.path.insert(0, str(Path(__file__).resolve().parents[2]))
from security.run_program import running_program

HOST = "home.example.com"
ADDRESS = "https://" + HOST
SESSIONS = {name: secrets.token_urlsafe(32) for name in ("ada", "ben", "cy", "closed", "expired")}
SECONDS = 50


class CheckError(Exception):
    """The check cannot go on."""


def mark_of(session):
    return hashlib.sha256(SESSIONS[session].encode("ascii")).hexdigest()


def write_files(folder, port):
    """The settings, and the book with its second file. Cy has lost the key, and one session of ada was closed, so these
    two do not stand there any more. One session of ada was not used for a month."""
    now = int(time.time() * 1000)
    hour, month = 3_600_000, 31 * 86_400_000

    def person(name, number, rooms, has_key=True):
        keys = [{"id": f"key{number}", "made": 0, "passkey": "{}"}] if has_key else []
        return {"id": name, "name": name.title(), "handle": "A" * 20 + str(number) + "A", "owner": name == "ada",
                "rooms": rooms, "keys": keys}

    def session(name, person, key, began=now - hour, last_used=now):
        return {"mark": mark_of(name), "person": person, "key": key, "began": began, "last_used": last_used,
                "last_yes": began}

    settings, book, last = folder / "settings.json", folder / "book.json", folder / "last.json"
    settings.write_text(json.dumps({"address": ADDRESS, "port": port, "book": str(book), "last_book": str(last),
                                    "machine": str(folder / "machine"), "home": "invented"}))
    text = json.dumps({"form": "house-book-2", "latest": now, "new_owner_key": None, "people": [
        person("ada", 1, None), person("ben", 2, sorted(SEES["ben"])), person("cy", 3, None, has_key=False),
    ], "sessions": [
        session("ada", "ada", "key1"), session("ben", "ben", "key2"),
        session("expired", "ada", "key1", began=now - month - hour, last_used=now - month),
    ]})
    # The first book has the number 1 in front, and the second file says that it is the last one.
    text = "1\n" + text
    book.write_text(text)
    stamp = {"number": 1, "sha256": hashlib.sha256(text.encode()).hexdigest()}
    last.write_text(json.dumps({"form": "house-last-book-1", "last": stamp, "next": None}))
    for file in settings, book, last:
        file.chmod(0o600)  # The house refuses a book that others may read.
    return settings, book


def free_port():
    with socket.socket() as one:
        one.bind(("127.0.0.1", 0))
        return one.getsockname()[1]


def target(kind, room=None, ask=None):
    return f"/api/home/v2/{kind}?ask={ask or secrets.token_hex(11)}" + (f"&room={room}" if room else "")


def question(person="ada", path=None, method="GET", host=HOST, origin=ADDRESS, site="same-origin",
             version="HTTP/1.1", newline="\r\n", more=(), body=b""):
    """The bytes of a question. Without anything it is a right one of ada, so a case names only what is wrong in it."""
    headers = {"Host": host, "Origin": origin, "Sec-Fetch-Site": site,
               "Cookie": person and f"__Host-cave={SESSIONS.get(person, person)}"}
    lines = [f"{method} {path or target('values')} {version}",
             *(f"{name}: {value}" for name, value in headers.items() if value), *more, "", ""]
    return newline.join(lines).encode("ascii") + body


def questions_by_hand():
    """Three right questions, and 24 that are each refused for one reason. The first expired one closes its session."""
    return [
        (200, question()), (200, question(path=target("names"))),
        (200, question(person="ben", path=target("values", "room-3"))),
        *((401, question(person=person)) for person in (None, "x" * 43, "cy", "closed", "expired", "expired")),
        (403, question(origin="https://elsewhere.example")),
        (403, question(origin=None, site=None)),
        (403, question(more=["Host: second.example"])),
        (403, question(host="other.example")),
        (403, question(path=target("values", "room-9"))),
        (403, question(person="ben", path=target("values", "room-1"))),
        (400, question(method="POST")), (400, question(method="HEAD")),
        (400, question(path="/nowhere")),
        (400, question(path=target("values", ask="a" * 21))),
        (400, question(path=target("values") + "&ask=" + "a" * 22)),
        (400, question(path=target("values").replace("ask", "%61sk"))),
        (400, question(version="HTTP/1.0")),
        ("no answer", question(newline="\n")),  # The empty line of the house is another one. It waits for ten seconds.
        (400, question(more=["X-Fill: " + "x" * 17000])),
        (400, question(more=[f"X-{number}: x" for number in range(61)])),
        (400, question(more=["Content-Length: 5"], body=b"12345")),
        (400, question(more=["X-Bad : value"])),
    ]


def until_closed(port, request):
    """What the house says until it closes the connection, and why that is not everything, if it is not."""
    until, said = time.monotonic() + 2, b""  # All in all, however slowly it comes.
    try:
        with socket.create_connection(("127.0.0.1", port), timeout=2) as connection:
            connection.sendall(request)
            while (left := until - time.monotonic()) > 0:
                connection.settimeout(left)
                piece = connection.recv(65536)
                if not piece:
                    return said, None
                said += piece
    except OSError as error:
        return said, str(error)
    return said, "timed out"


@contextlib.contextmanager
def answer_to(port, path, person, seconds):
    """Ask as the app does it, and hand out the answer as soon as its head has come."""
    with contextlib.closing(http.client.HTTPConnection("127.0.0.1", port, timeout=seconds)) as connection:
        connection.putrequest("GET", path, skip_host=True, skip_accept_encoding=True)
        for name, value in ("Host", HOST), ("Origin", ADDRESS), ("Cookie", "__Host-cave=" + SESSIONS[person]):
            connection.putheader(name, value)
        connection.endheaders()
        with connection.getresponse() as answer:
            yield answer


class Visit:
    """What the check asks while the program runs once. It hands everything that comes to its watch."""

    def __init__(self, port):
        self.port = port
        self.watch = Watch(SESSIONS.values())
        self.lock = threading.Lock()  # The two open lines and the questions use the watch at the same time.
        self.is_over = threading.Event()
        self.began = time.monotonic()

    def now(self):
        return time.monotonic() - self.began

    def note(self, error):
        self.watch.note(self.now(), str(error))

    @contextlib.contextmanager
    def of(self, command):
        """The program runs during this block. The clock starts before it, so nothing seems to come too early."""
        self.began = time.monotonic()
        with running_program(command) as self.process:
            try:
                self.wait_until_it_answers()
                yield
            finally:
                self.is_over.set()

    def wait_until_it_answers(self):
        """The first line on the standard error says so. The rest is thrown away, but somebody has to read it."""
        first = queue.SimpleQueue()

        def read():
            with contextlib.suppress(ValueError):  # The visit has ended while the program was still talking.
                first.put(self.process.stderr.readline())
                for _ in self.process.stderr:
                    pass

        threading.Thread(target=read, daemon=True).start()
        try:
            if not first.get(timeout=10):
                raise CheckError("the program has ended without a word, or it has closed its standard error")
        except queue.Empty:
            raise CheckError("the program said nothing for 10 seconds") from None

    def need_the_program(self):
        if self.process.poll() is not None:
            raise CheckError("the program has ended by itself")

    def kernel_clock_is_not_set(self):
        """A real program answers 503 until the kernel says that its clock was set."""
        self.need_the_program()
        with answer_to(self.port, target("values"), "ada", 10) as answer:
            return answer.status == 503

    def ask_by_hand(self, questions):
        """Each question has a connection of its own."""
        for wanted, request in questions:
            self.need_the_program()
            said, trouble = until_closed(self.port, request)
            with self.lock:
                self.watch.by_hand(self.now(), wanted, said, trouble)

    def ask(self, person, kind, room=None):
        """One question for the names or for the values."""
        ask, asked = secrets.token_hex(11), self.now()
        try:
            with answer_to(self.port, target(kind, room, ask), person, 1) as answer:
                body = answer.read()
        except Exception as error:
            self.note(f"{person} {kind}: {error}")
            return
        came = self.now()
        head = answer.status, {name.lower(): value for name, value in answer.getheaders()}
        with self.lock:
            if kind == "names":
                self.watch.names(person, came, ask, *head, body)
            else:
                self.watch.values(person, asked, came, room, ask, *head, body)

    def open_lines(self):
        for person in SEES:
            self.watch.opens(person, self.now())
            threading.Thread(target=self.listen, args=(person,), daemon=True).start()

    def listen(self, person):
        """Read the open line of one person, word by word. It has to stay open until the visit is over."""
        word = b""
        try:
            with answer_to(self.port, "/api/home/v2/changes", person, 20) as answer:
                if answer.status != 200:
                    raise CheckError(f"the status is {answer.status} and not 200")
                while line := answer.readline(65536):
                    word += line
                    if len(word) > 65536:
                        raise CheckError("a word is too long")
                    if line in (b"\n", b"\r\n"):
                        with self.lock:
                            if self.is_over.is_set():
                                return
                            self.watch.word(person, self.now(), word.decode("utf-8"))
                        word = b""
            raise CheckError("it has ended")
        except Exception as error:
            if not self.is_over.is_set():
                self.note(f"{person}, open line: {error}")

    def ask_every_second(self):
        """Both ask for the whole home each second, and now and then for the names and for one of their rooms."""
        began = time.monotonic()
        for second in range(SECONDS):
            time.sleep(max(0, began + second - time.monotonic()))
            self.need_the_program()
            if time.monotonic() - began > SECONDS + 2:
                raise CheckError("the answers took too long")
            for person in SEES:
                if second % 10 == 0:
                    self.ask(person, "names")
                self.ask(person, "values")
                if second % 3 == 2:
                    rooms = sorted(SEES[person])
                    self.ask(person, "values", rooms[second // 3 % len(rooms)])
        time.sleep(max(0, began + SECONDS - time.monotonic()))
        with self.lock:
            self.is_over.set()
            self.watch.ends(self.now())


def main():
    real_clock = len(sys.argv) == 3 and sys.argv[2] == "--real-clock"
    if len(sys.argv) != 2 and not real_clock:
        print("usage: whole_house.py PROGRAM [--real-clock]")
        return 1
    port = free_port()
    first, second = Visit(port), Visit(port)
    visit = first
    try:
        with tempfile.TemporaryDirectory(prefix="whole-house-") as folder:
            settings, book = write_files(Path(folder).resolve(), port)
            command = [os.path.abspath(sys.argv[1]), "run", str(settings)]
            if not real_clock:
                command.append("clock-is-set")
            with first.of(command):
                if real_clock and first.kernel_clock_is_not_set():
                    print("the kernel of this machine does not say that its clock was set")
                    return 1
                # The lines come first. The questions by hand take two seconds, and by then the first news is over.
                first.open_lines()
                first.ask_by_hand(questions_by_hand())
                first.ask_every_second()
            visit = second
            with second.of(command):
                second.ask_by_hand([(200, question()), (401, question(person="expired")), (401, question(person="cy"))])
                second.ask("ben", "names")
                second.ask("ben", "values")
                # In front of the book stands its number, in a line of its own.
                sessions = json.loads(book.read_text().partition("\n")[2])["sessions"]
                if mark_of("expired") in [one["mark"] for one in sessions]:
                    second.note("the expired session still stands in the book")
    except Exception as error:
        visit.note(error)
    wrong = sorted(first.watch.wrong)
    wrong += [(moment, "after the new start: " + sentence) for moment, sentence in sorted(second.watch.wrong)]
    # The first ones, and the last one: it says why the check could not go on.
    for moment, sentence in wrong[:20] + wrong[20:][-1:]:
        print(f"{moment:.1f}s: {sentence}")
    print(first.watch.seen())
    return 1 if wrong else 0


if __name__ == "__main__":
    sys.exit(main())
