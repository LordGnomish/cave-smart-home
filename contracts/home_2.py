"""The contract cave-home-2 in Python, for tests. home-2.md says in words what this does, and home-2.json has the examples.

Nothing here talks to a home, and no program of a home or of a screen uses it.
"""

import json
import re

CONTRACT, MOST_BYTES = "cave-home-2", 262144
ID, WORD, ASK = re.compile(r"[a-z0-9][a-z0-9._-]{0,63}"), re.compile(r"[a-z]{1,32}"), re.compile(r"[A-Za-z0-9_-]{22,64}")
FIELD = re.compile(r"[a-z][a-z0-9_]{0,31}")
KINDS = {"lamp": {"on": None, "brightness": (0, 100)}, "air": {"temperature": (-60, 100), "humidity": (0, 100), "co2": (0, 20000)}}
VALUES, NAMES = {"contract", "site", "room", "ask", "things"}, {"contract", "site", "ask", "rooms", "things"}
THING, NAMED = {"id", "room", "kind", "age", "holds", "values", "why"}, {"id", "room", "kind", "name", "can"}
UNSEEN = re.compile("[\0-\x1f\x7f-\xa0\xad\u1680\u2000-\u200f\u2028-\u202f\u205f-\u206f\u3000\ufeff]")


class No(ValueError):
    """What is wrong, in words. Whoever gets it does not repair anything."""


def need(right, what):
    if not right:
        raise No(what)


def fits(rule, value):
    return isinstance(value, str) and bool(rule.fullmatch(value))


def is_whole(value, least, most):
    return type(value) in (int, float) and value == int(value) and least <= value <= most


def read(body):
    """One JSON value out of bytes, more strictly than Python does it."""

    def once(pairs):
        need(len({name for name, _ in pairs}) == len(pairs), "a name stands there twice")
        return dict(pairs)

    def finite(text):
        need(abs(float(text)) != float("inf"), "a number that is not finite")
        return float(text)

    def whole(text):  # what JavaScript can hold exactly. The length comes first, because int gives up on thousands of digits
        need(len(text) <= 17 and abs(int(text)) < 2**53, "a whole number that is too large")
        return int(text)

    def strange(text):
        raise No(f"{text} is no number")

    need(len(body) <= MOST_BYTES, "too many bytes")
    try:
        value = json.loads(body.decode("utf-8"), object_pairs_hook=once, parse_int=whole, parse_float=finite, parse_constant=strange)
        json.dumps(value, ensure_ascii=False).encode("utf-8")  # half of a character, written as an escape, does not pass here
    except UnicodeError:
        raise No("no UTF-8") from None
    except (json.JSONDecodeError, RecursionError):
        raise No("no JSON") from None
    return value


def check_top(answer, fields, site, ask):
    need(isinstance(answer, dict) and set(answer) == fields, "other names on top")
    need(answer["contract"] == CONTRACT, "another contract")
    need(fits(ID, answer["site"]) and answer["site"] == site, "another home")
    need(fits(ASK, answer["ask"]) and answer["ask"] == ask, "the answer to another question")
    need(isinstance(answer["things"], list) and len(answer["things"]) <= 256, "too many things")


def is_plain(values):
    """At most 32 fields, and each has a single value: no list, no object, no long text."""
    if not isinstance(values, dict) or len(values) > 32 or not all(fits(FIELD, name) for name in values):
        return False
    return not any(isinstance(one, (list, dict)) or (isinstance(one, str) and len(one) > 64) for one in values.values())


def check_thing(thing, fields, seen):
    need(isinstance(thing, dict) and set(thing) == fields, "other names in a thing")
    need(fits(ID, thing["id"]) and thing["id"] not in seen, "an id that is wrong or stands there twice")
    need(fits(ID, thing["room"]) and fits(WORD, thing["kind"]), "a room or a kind that is wrong")
    seen.add(thing["id"])


def check_values(answer, site, room, ask):
    """Says No, or nothing."""
    check_top(answer, VALUES, site, ask)
    need(answer["room"] == room, "another room")
    seen = set()
    for thing in answer["things"]:
        check_thing(thing, THING, seen)
        need(room is None or thing["room"] == room, "a thing of another room")
        need(thing["why"] is None or fits(WORD, thing["why"]), "why is no word")
        if thing["values"] is None:
            need(thing["age"] is None and thing["holds"] is None and thing["why"] is not None, "nothing is known, and it does not say why")
            continue
        need(is_whole(thing["age"], 0, 10**9) and is_whole(thing["holds"], 1, 86400), "an age or a time that is wrong")
        need(is_plain(thing["values"]), "values are no object with single values")
        need(any(one is not None for one in thing["values"].values()), "values without any value")
        for name, limits in KINDS.get(thing["kind"], {}).items():
            need(name in thing["values"], f"{name} is not there")
            value = thing["values"][name]
            if limits is None:
                need(value is None or type(value) is bool, f"{name} is wrong")
            else:
                need(value is None or (type(value) in (int, float) and limits[0] <= value <= limits[1]), f"{name} is wrong")


def check_names(answer, site, ask):
    """Says No, or nothing."""

    def is_name(text):
        return isinstance(text, str) and 1 <= len(text) <= 60 and text == text.strip(" ") and not UNSEEN.search(text)

    check_top(answer, NAMES, site, ask)
    rooms, seen = answer["rooms"], set()
    need(isinstance(rooms, list) and len(rooms) <= 64, "too many rooms")
    for room in rooms:
        need(isinstance(room, dict) and set(room) == {"id", "name"} and fits(ID, room["id"]) and is_name(room["name"]), "a room that is wrong")
    known = {room["id"] for room in rooms}
    need(len(known) == len(rooms), "a room stands there twice")
    for thing in answer["things"]:
        check_thing(thing, NAMED, seen)
        need(thing["room"] in known, "a thing in a room that is not there")
        need(is_name(thing["name"]) and is_plain(thing["can"]), "a name or a can that is wrong")
        if thing["kind"] == "lamp":
            need({"dim_from", "dim_step"} <= set(thing["can"]), "a lamp that does not say if it can be dimmed")
            dim = [thing["can"]["dim_from"], thing["can"]["dim_step"]]
            need(dim == [None, None] or all(type(one) in (int, float) and 0 < one <= 100 for one in dim), "a lamp that is dimmed in a way that cannot be")


def called(names, thing):
    """The name of a thing and the name of its room. Nothing, if the names know something else under this id."""
    for one in names["things"]:
        if all(one[field] == thing[field] for field in ("id", "room", "kind")):
            return one["name"], next(room["name"] for room in names["rooms"] if room["id"] == one["room"])
    return None, None


class Client:
    """What a screen knows and may show. One for each session and each room. A time is (stopwatch, clock) in milliseconds."""

    def __init__(self, site, room):
        self.site, self.room, self.state = site, room, "nothing"
        self.asked = {}  # the questions without an answer. Only the last one is open, the others were given up
        self.open = self.last = self.sent = None
        self.gone = 0

    def asks(self, word, now):
        """A new question goes out. The one before is given up."""
        if self.state not in ("signed_out", "not_allowed"):
            self.asked[word], self.open = now, word

    def was_away(self):
        """The page was hidden, the app in the background, or the device slept. Nobody knows for sure how long."""
        self.open = None
        self.state = "lost" if self.state == "good" else self.state

    def hears(self, word, answer):
        """answer is (status, type, bytes), or one of "network", "timeout" and "redirect"."""
        if word not in self.asked:
            return
        sent, is_open = self.asked.pop(word), self.open == word
        status, kind, body = answer if isinstance(answer, tuple) else (None, "", b"")
        kind = kind.split(";")[0].strip().lower()
        if answer == "redirect" or status in (401, 403) or (status == 200 and kind == "text/html"):  # this is about the session, so it always counts
            self.state = "not_allowed" if status == 403 else "signed_out"
            self.asked, self.open, self.last = {}, None, None
        elif is_open:
            try:
                need(status == 200 and kind == "application/json", "no answer that can be read")
                values = read(body)
                check_values(values, self.site, self.room, word)
                self.state, self.last, self.sent, self.gone = "good", values, sent, 0
            except No:
                self.state = "lost" if self.last else "nothing"

    def shows(self, now):
        """The state, and for each thing: (id, new or old or unknown or strange, its age in whole seconds, its values, why)."""
        things = []
        if self.last:  # it only grows until the next answer, so what is old stays old, whatever somebody does to the clock
            self.gone = max(self.gone, now[0] - self.sent[0], now[1] - self.sent[1])
        for thing in self.last["things"] if self.last else ():
            if thing["kind"] not in KINDS:
                things.append((thing["id"], "strange", None, None, None))
                continue
            values = {name: thing["values"][name] for name in KINDS[thing["kind"]]} if thing["values"] else {}
            if all(one is None for one in values.values()):
                things.append((thing["id"], "unknown", None, None, thing["why"]))
                continue
            age = 1000 * int(thing["age"]) + self.gone
            is_new = self.state == "good" and thing["why"] is None and age < 1000 * thing["holds"]
            things.append((thing["id"], "new" if is_new else "old", age // 1000, values, thing["why"]))
        return self.state, things
