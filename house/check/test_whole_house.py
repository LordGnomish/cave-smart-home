"""whole_house.py, tried with a small house in Python, and with programs that are no house at all."""
import contextlib
import hashlib
import io
import json
import os
from pathlib import Path
import socket
import socketserver
import sys
import tempfile
import threading
import time
from types import SimpleNamespace
import unittest
from unittest import mock

from test_watch import A_NO, changed, names_document, values_document
import watch
import whole_house as house
from security.run_program import run_program

MONTH = 30 * 86_400_000
YES = "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nCache-Control: no-store\r\n"


class Server(socketserver.ThreadingTCPServer):
    allow_reuse_address = daemon_threads = True


@contextlib.contextmanager
def serving(play, port=0):
    """Give each connection at 127.0.0.1 to play, and hand out the port."""
    with Server(("127.0.0.1", port), lambda connection, *_: play(connection)) as server:
        threading.Thread(target=server.serve_forever, args=(0.01,), daemon=True).start()
        try:
            yield server.server_address[1]
        finally:
            server.shutdown()


class SmallHouse:
    """It keeps the rules of the real one, and writes down which of them each question breaks."""
    poll = staticmethod(lambda: None)  # The program goes on.

    def __init__(self):
        self.starts, self.broken = 0, []

    @contextlib.contextmanager
    def running_program(self, command):
        """Stands in for the real one. No program runs, but a server in this one."""
        settings = json.loads(Path(command[2]).read_text())
        self.book, self.began, self.starts = Path(settings["book"]), time.monotonic(), self.starts + 1
        self.over = threading.Event()
        with serving(self.play, settings["port"]):
            yield SimpleNamespace(stderr=io.BytesIO(b"It answers.\n"), poll=self.poll)
            self.over.set()

    def play(self, connection):
        """Read one question, and say no if it breaks a rule, or answer it."""
        raw = b""
        while b"\r\n\r\n" not in raw and b"\n\n" not in raw:
            raw += connection.recv(65536)
        text, book = raw.decode(), json.loads(self.book.read_text())
        head, _, body = text.replace("\r\n", "\n").partition("\n\n")
        first, *lines = head.split("\n")
        method, path, version = first.split(" ")
        names, headers = [line.partition(":")[0] for line in lines], dict(line.split(": ", 1) for line in lines)
        kind, _, query = path.removeprefix("/api/home/v2/").partition("?")
        asked = dict(part.partition("=")[::2] for part in query.split("&"))
        ask, room = asked.get("ask"), asked.get("room")
        mark = hashlib.sha256(headers.get("Cookie", "").removeprefix("__Host-cave=").encode()).hexdigest()
        session = next((one for one in book["sessions"] if one["mark"] == mark), None)
        person = next((one for one in book["people"] if session and one["id"] == session["person"]), None)
        rules = {
            "whole lines": (None, "\n" not in text.replace("\r\n", "")), "bytes": (400, len(raw) <= 16384),
            "headers": (400, len(lines) <= 64), "names": (400, not any(name.endswith(" ") for name in names)),
            "no post": (400, method != "POST"), "no head": (400, method != "HEAD"),
            "version": (400, version == "HTTP/1.1"), "body": (400, not body and "Content-Length" not in names),
            "path": (400, kind in ("values", "names", "changes")), "once": (400, query.count("ask=") <= 1),
            "escape": (400, "%" not in path), "long": (400, ask is None or len(ask) >= 22),
            "session": (401, "Cookie" in names), "known": (401, session or "Cookie" not in names),
            "key": (401, not person or not person["key_taken_away"]),
            "closed": (401, not session or not session["closed"]),
            "used": (401, not session or book["latest"] - session["last_used"] < MONTH),
            "one host": (403, names.count("Host") == 1), "host": (403, f"Host: {house.HOST}" in lines),
            "origin": (403, headers.get("Origin") in (None, house.ADDRESS)),
            "site": (403, "Origin" in names or headers.get("Sec-Fetch-Site") == "same-origin"),
            "room": (403, room is None or room in watch.ROOMS),
            "right": (403, room not in watch.ROOMS or not person or room in (person["rooms"] or watch.ROOMS)),
        }
        broken = [name for name, (_, is_kept) in rules.items() if not is_kept]
        self.broken.append(" ".join(broken))
        if "used" in broken:
            self.close(book, session)
        if broken:
            status = rules[broken[0]][0]
            connection.sendall(A_NO.replace(b"400", b"%d" % status) if status else b"")
        elif kind == "changes":
            self.line(person["id"], lambda text: connection.sendall(text.encode()))
        else:
            body = json.dumps(self.document(person["id"], kind, room, ask))
            connection.sendall(f"{YES}Content-Length: {len(body)}\r\n\r\n{body}".encode())

    def close(self, book, session):
        session["closed"] = True
        self.book.write_text(json.dumps(book))

    def line(self, person, say):
        """Everybody hears of everything at once, and of air-2 after 1.2 seconds."""
        say(YES + "\r\n" + watch.HERE + changed(*sorted(watch.SEES[person])))
        self.over.wait(self.began + 1.2 - time.monotonic())
        if person == "ada":
            say(changed("room-2"))
        self.over.wait(9)

    def document(self, person, kind, room, ask):
        if kind == "names":
            return names_document(person, ask)
        return values_document(person, room, ask, unseen=("air-2",) if time.monotonic() < self.began + 1.2 else ())


class WholeHouseTests(unittest.TestCase):
    def run_with(self, seconds=1, **mistake):
        """The exit code of the check and what it prints. A mistake is another method for the small house."""
        self.small, said = type("Small", (SmallHouse,), mistake)(), io.StringIO()
        # The clock of the check starts at 44 seconds, so the moment of air-2 comes soon.
        least = {"answers": 13, "noes": 24, "words changed for ada": 1}
        with mock.patch.multiple(house, SECONDS=seconds, running_program=self.small.running_program), \
                mock.patch.object(house.Visit, "now", lambda visit: 44 + time.monotonic() - visit.began), \
                mock.patch.object(watch, "LEAST", least), mock.patch.object(sys, "argv", ["whole_house.py", "small"]), \
                contextlib.redirect_stdout(said):
            code = house.main()
        self.assertFalse(self.small.book.parent.exists())
        return code, said.getvalue()

    def assert_says(self, sentences, **mistake):
        code, said = self.run_with(**mistake)
        self.assertEqual(1, code)
        for sentence in sentences:
            self.assertIn(sentence, said)

    def test_a_right_house_passes_and_each_no_has_one_reason(self):
        self.assertEqual((0, "answers=13 words=5 noes=24\n"), self.run_with(seconds=3))
        self.assertEqual("session, known, key, closed, used, closed used, origin, site, one host, host, room, right, "
                         "no post, no head, path, long, once, escape, version, whole lines, bytes, headers, body, "
                         "names, closed used, key", ", ".join(filter(None, self.small.broken)))
        # After the new start: the right question of ada, the two noes, and the names and the values for ben.
        self.assertEqual(["", "closed used", "key", "", ""], self.small.broken[-5:])

    def test_what_the_house_has_forgotten_after_the_new_start(self):
        def document(self, person, *asked):
            return SmallHouse.document(self, "ada" if self.starts == 2 else person, *asked)

        self.assert_says([f"after the new start: ben {kind}: ben must not see lamp-1" for kind in ("names", "values")],
                         document=document)
        self.assert_says(["after the new start: the expired session is not closed in the book"],
                         close=lambda *_: None)

    def test_the_open_line_stays_open_and_the_program_goes_on(self):
        def line(self, person, say):
            say({"ada": YES.replace("200", "503") + "\r\n", "ben": YES + "\r\n" + watch.HERE}[person])

        self.assert_says(["ada, open line: the status is 503 and not 200", "ben, open line: it has ended"], line=line)
        self.assert_says(["ada, open line: a word is too long", "the program has ended by itself"], seconds=2,
                         line=lambda self, _, say: say(YES + "\r\n" + "x" * 70000),
                         poll=lambda self: 0 if time.monotonic() > self.began + 0.5 else None)

    def test_nothing_that_is_printed_holds_the_word_of_a_session(self):
        def play(self, connection):
            session = connection.recv(65536).partition(b"__Host-cave=")[2]
            connection.sendall(session.partition(b"\r\n")[0] + b"\r\n\r\n")

        said = self.run_with(play=play)[1]
        self.assertIn("ada, open line: (the word of a session)\n", said)
        self.assertEqual([], [name for name, session in house.SESSIONS.items() if session in said])
        self.assertEqual(22, len(said.splitlines()), "the first 20 sentences, the last one, and how much there was")

    def test_an_answer_by_hand_is_whole_when_the_house_closes_the_connection_within_two_seconds(self):
        for wanted, pieces, sentences in (
                (400, [(0, A_NO[:9]), (0.4, A_NO[9:])], []), (400, [(0, A_NO), (3, b"")], ["timed out"]),
                (400, [(0.1, b"x")] * 30, ["timed out"]), (400, [(0, A_NO), (0, None)], ["Connection reset by peer"]),
                ("no answer", [(3, b"")], []), ("no answer", [(1.8, b"x"), (1, b"")], ["wants no answer and got one"])):
            def play(connection, pieces=pieces):
                connection.recv(65536)
                with contextlib.suppress(OSError):  # The check has gone away.
                    for pause, piece in pieces:
                        time.sleep(pause)
                        connection.sendall(piece or b"")
                        if piece is None:  # It closes without waiting, and the other side hears of a reset.
                            connection.setsockopt(socket.SOL_SOCKET, socket.SO_LINGER, b"\1" + b"\0" * 7)
                            connection.close()

            with self.subTest(pieces=pieces[:2]), serving(play) as port:
                visit, began = house.Visit(port), time.monotonic()
                visit.process = SimpleNamespace(poll=lambda: None)
                visit.ask_by_hand([(wanted, b"a question")])
                self.assertLess(time.monotonic() - began, 2.5)
                for sentence, (_, said) in zip(sentences, visit.watch.wrong, strict=True):
                    self.assertIn(sentence, said)

    def test_answers_that_take_too_long_end_the_check(self):
        visit, clock = house.Visit(0), iter(range(0, 999, 2))
        visit.process = SimpleNamespace(poll=lambda: None)
        slow = SimpleNamespace(monotonic=lambda: next(clock), sleep=lambda _: None)
        with mock.patch.object(house, "time", slow), mock.patch.object(visit, "ask"), \
                self.assertRaisesRegex(house.CheckError, "the answers took too long"):
            visit.ask_every_second()

    def test_a_program_that_is_no_house(self):
        """The check says what is wrong. Afterwards the program is gone, and so is the folder."""
        for code, sentence in (
                ("time.sleep(60)", "the program said nothing for 10 seconds"),
                ("sys.exit(0)", "the program has ended without a word"),
                ("print('It answers.', file=sys.stderr, flush=True)", "the program has ended by itself")):
            with self.subTest(sentence=sentence), tempfile.TemporaryDirectory() as folder:
                program = Path(folder, "program")
                program.write_text(f"#!{sys.executable}\nimport os, sys, time\n"
                                   f"print(os.getpid(), sys.argv[2], file=open(__file__ + '.seen', 'w'))\n{code}\n")
                program.chmod(0o700)
                command = [sys.executable, "-B", house.__file__, str(program)]
                done = run_program(command, timeout=14, text=True, capture_output=True)
                self.assertEqual((1, ""), (done.returncode, done.stderr))
                self.assertIn(sentence, done.stdout)
                pid, settings = Path(folder, "program.seen").read_text().split()
                self.assertFalse(Path(settings).parent.exists())
                with self.assertRaises(ProcessLookupError):
                    os.kill(int(pid), 0)
