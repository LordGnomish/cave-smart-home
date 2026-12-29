"""The invented home, and the one class that judges what the house says about it in its first 50 seconds.

Nothing here asks the house. whole_house.py does that, and hands in every answer and every word with its moment: the
seconds since the program was started.
"""
from pathlib import Path
import re
import sys

# The contract lies outside of house/, because the panel and the app keep it too.
sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "contracts"))
import home_2

# The home of house/src/invented.rs. lamp-4 cannot be dimmed, air-2 is heard for the first time after 45 seconds, and
# lamp-11 and lamp-12 go wrong on purpose.
SITE = "site-1"
ROOMS = {
    "room-1": ("lamp-1", "lamp-2", "lamp-3", "air-1"),
    "room-2": ("lamp-4", "lamp-5", "lamp-6", "air-2"),
    "room-3": ("lamp-7", "lamp-8", "lamp-9"),
    "room-4": ("lamp-10", "lamp-11", "lamp-12", "air-3"),
}
KIND = {thing: thing.split("-")[0] for things in ROOMS.values() for thing in things}
SEES = {"ada": {"room-1", "room-2", "room-3", "room-4"}, "ben": {"room-3", "room-4"}}
HERE = "event: here\ndata: {}\n\n"
CHANGED = "event: changed\ndata: "

# Whoever has seen less than this cannot say that all is well. Three right runs had the same numbers.
LEAST = {
    # They had 145. Both ask for the whole home each second, for a room every third second, and for the names every
    # tenth, and three questions are by hand. The least is the whole home for both in 45 of the 50 seconds.
    "answers": 90,
    # Each question by hand that has to be refused, once. What counts is that it was asked and judged: a no that gets
    # lost on the way has a sentence of its own.
    "noes": 24,
    # Only two things are news in this time: the house hears its things 0.2 seconds after the start, and air-2 after 45
    # seconds. Ben does not see air-2. Nobody switches a lamp in the first two minutes.
    "words changed for ada": 2,
    "words changed for ben": 1,
}


class Watch:
    """Everything that was wrong, and how much there was to judge."""

    def __init__(self, secrets=()):
        self.secrets = tuple(secrets)  # the words of the sessions
        self.wrong = []  # (moment, sentence)
        self.answers = 0
        self.noes = 0
        self.opened = dict.fromkeys(SEES, 0)  # the moment at which each person has opened the line
        self.words = {person: [] for person in SEES}  # (moment, here or changed, rooms)
        self.last = {}  # the last answer about the whole home for each person: (asked, came, things)
        self.changes = []  # what was different from one answer to the next: (person, since, until, thing, room)
        self.dims = {person: {} for person in SEES}  # (dim_from, dim_step) of each lamp that can be dimmed
        self.heard = set()

    def note(self, moment, sentence):
        """The only way into the list. The house may have repeated the word of a session, but no sentence does."""
        for secret in self.secrets:
            sentence = sentence.replace(secret, "(the word of a session)")
        self.wrong.append((moment, " ".join(sentence.split())))

    def by_hand(self, moment, wanted, said, trouble=None):
        """What came for a question that was written by hand, and why it is not the whole answer, if it is not.

        Wanted is a status, or "no answer" when not a single byte may come.
        """
        if wanted == 200:
            self.answers += 1
        else:
            self.noes += 1
        head = re.match(rb"\S+ (\d+) .*?\r\n\r\n", said, re.DOTALL)
        status = int(head[1]) if head else "no status"
        if wanted == "no answer":
            if said:
                self.note(moment, f"a question by hand wants no answer and got one with {status}")
        elif trouble:
            self.note(moment, f"a question by hand wants a {wanted}: {trouble}")
        elif status != wanted:
            self.note(moment, f"a question by hand wants a {wanted} and got {status}")
        elif wanted != 200 and said[head.end():]:
            self.note(moment, f"the {wanted} says more than that")

    def names(self, person, came, ask, status, headers, body):
        label = f"{person} names"
        document = self.document(label, came, status, headers, body, home_2.check_names, ask)
        if document is None:
            return
        rooms = {room["id"] for room in document["rooms"]}
        for room in sorted(SEES[person] - rooms):
            self.note(came, f"{label}: {room} is missing")
        for room in sorted(rooms - SEES[person]):
            self.note(came, f"{label}: {person} must not see {room}")
        self.compare(label, came, person, None, document["things"])
        self.dims[person] = {}
        for lamp in (thing for thing in document["things"] if thing["kind"] == "lamp"):
            dim = lamp["can"]["dim_from"], lamp["can"]["dim_step"]
            if dim != (None, None):
                self.dims[person][lamp["id"]] = dim
            if (dim == (None, None)) != (lamp["id"] == "lamp-4"):
                self.note(came, f"{label}: only lamp-4 cannot be dimmed, and {lamp['id']} says something else")

    def values(self, person, asked, came, room, ask, status, headers, body):
        """The room is the one that was asked for, or None for the whole home."""
        label = f"{person} values"
        document = self.document(label, came, status, headers, body, home_2.check_values, room, ask)
        if document is None:
            return
        things = self.compare(label, came, person, room, document["things"])
        for thing in document["things"]:
            self.check_thing(person, came, thing)
        if room is None:
            self.compare_with_last(person, asked, came, things)

    def document(self, label, came, status, headers, body, check, *asked):
        """What stands in an answer, or None when its head is wrong or when it does not keep the contract."""
        self.answers += 1
        kept = [part.strip().lower() for part in headers.get("cache-control", "").split(",")]
        wrong = [sentence for is_right, sentence in (
            (status == 200, f"the status is {status} and not 200"),
            (headers.get("content-type", "").split(";")[0].strip().lower() == "application/json",
             "Content-Type is not application/json"),
            ("no-store" in kept, "Cache-Control is not no-store"),
            (headers.get("content-length") == str(len(body)), "Content-Length does not count the bytes"),
        ) if not is_right]
        for sentence in wrong:
            self.note(came, f"{label}: {sentence}")
        if wrong:
            return None
        try:
            document = home_2.read(body)
            check(document, SITE, *asked)
        except home_2.No as error:
            self.note(came, f"{label}: {error}")
            return None
        return document

    def compare(self, label, came, person, room, things):
        """Exactly the things that belong into this answer, each in its room and with its kind."""
        found = {thing["id"]: thing for thing in things}
        wanted = {thing for one in ([room] if room else SEES[person]) for thing in ROOMS[one]}
        for one in sorted(wanted - found.keys()):
            self.note(came, f"{label}: {one} is missing")
        for one in sorted(found.keys() - wanted):
            self.note(came, f"{label}: {person} must not see {one}, or it is invented")
        for one in sorted(found.keys() & wanted):
            if one not in ROOMS.get(found[one]["room"], ()):
                self.note(came, f"{label}: {one} is in another room")
            if found[one]["kind"] != KIND[one]:
                self.note(came, f"{label}: {one} has another kind")
        return found

    def check_thing(self, person, came, thing):
        one, values = thing["id"], thing["values"]
        if values is None:
            if one != "air-2" and came > 2:
                self.note(came, f"{person}: {one} was not heard within two seconds")
            return
        if one == "air-2" and one not in self.heard and not 45 <= came <= 47:
            self.note(came, "air-2 was heard for the first time, and that is right only between 45 and 47 seconds")
        self.heard.add(one)
        if one not in ("lamp-11", "lamp-12"):
            if thing["why"] is not None:
                self.note(came, f"{person}: {one} was heard but says {thing['why']}")
            if thing["age"] > thing["holds"]:
                self.note(came, f"{person}: {one} is older than its holds")
        if thing["kind"] == "lamp":
            self.check_brightness(person, came, one, values["brightness"])

    def check_brightness(self, person, came, lamp, brightness):
        """The contract has looked already that it is nothing or a number from 0 to 100."""
        if (brightness is None) != (lamp == "lamp-4"):
            self.note(came, f"{person}: only lamp-4 has no brightness, and {lamp} says something else")
        elif lamp in self.dims[person]:
            lowest, step = self.dims[person][lamp]
            steps = (brightness - lowest) / step
            if steps < 0:
                self.note(came, f"{person}: {lamp} has a brightness below dim_from")
            elif abs(steps - round(steps)) > 0.000001:
                self.note(came, f"{person}: {lamp} has a brightness that is not a dim_step")

    def compare_with_last(self, person, asked, came, things):
        """Nothing gets older faster than the clock. What is different needs a word on the line: ends() looks for it."""
        if person in self.last:
            last_asked, last_came, last_things = self.last[person]
            for one in sorted(things.keys() & last_things.keys()):
                old, new = last_things[one], things[one]
                if (old["values"], old["why"]) != (new["values"], new["why"]):
                    self.changes.append((person, last_asked, came + 1, one, new["room"]))
                elif new["values"] is not None and new["age"] > old["age"] + came - last_came + 2:
                    self.note(came, f"{person}: {one} grew older than the clock allows")
        self.last[person] = asked, came, things

    def opens(self, person, moment):
        self.opened[person] = moment

    def word(self, person, moment, text):
        """One word on the open line, with the empty line behind it."""
        said = self.words[person]
        kind = "here" if text == HERE else "changed"
        if not said and moment - self.opened[person] > 1:
            self.note(moment, f"{person}: the first word took more than a second")
        if not said and kind != "here":
            self.note(moment, f"{person}: the first word is not here")
        if said and moment - said[-1][0] > 16:
            self.note(moment, f"{person}: the line was quiet for more than 16 seconds")
        same = [at for at, old, _ in said if old == kind]
        if same and moment - same[-1] < 0.4:
            self.note(moment, f"{person}: two words {kind} are less than 0.4 seconds apart")
        said.append((moment, kind, self.rooms_of(person, moment, text) if kind == "changed" else []))

    def rooms_of(self, person, moment, text):
        """The rooms that a word names, or none when it has another form."""
        try:
            home_2.need(text.startswith(CHANGED) and text.endswith("\n\n"), "neither here nor changed")
            data = home_2.read(text[len(CHANGED):-2].encode())
            home_2.need(isinstance(data, dict) and set(data) == {"rooms"}, "other names than rooms")
            rooms = data["rooms"]
            home_2.need(isinstance(rooms, list) and rooms and all(isinstance(room, str) for room in rooms), "no rooms")
        except home_2.No as error:
            self.note(moment, f"{person}: a word has another form: {error}")
            return []
        if len(set(rooms)) < len(rooms):
            self.note(moment, f"{person}: a room stands twice in a word")
        for room in sorted(set(rooms) - SEES[person]):
            self.note(moment, f"{person}: the line names {room}, which {person} must not see")
        return rooms

    def ends(self, moment):
        """The 50 seconds are over. Now it shows what has not come."""
        seen = {"answers": self.answers, "noes": self.noes}
        for person, said in self.words.items():
            seen[f"words changed for {person}"] = len([rooms for _, _, rooms in said if rooms])
            if not said:
                self.note(moment, f"{person}: no word came on the line")
            elif moment - said[-1][0] > 16:
                self.note(moment, f"{person}: the line was quiet for more than 16 seconds")
            if person not in self.last:
                self.note(moment, f"{person}: no right answer about the whole home came")
        for person, since, until, one, room in self.changes:
            was_told = any(since <= at <= until and room in rooms for at, _, rooms in self.words[person])
            if until <= moment and not was_told:
                self.note(until, f"{person}: {one} changed without a word about {room} in time")
        if KIND.keys() - self.heard:
            self.note(moment, "never heard: " + ", ".join(sorted(KIND.keys() - self.heard)))
        for what, least in LEAST.items():
            if seen[what] < least:
                self.note(moment, f"only {seen[what]} {what}, and a right run has at least {least}")

    def seen(self):
        words = sum(len(said) for said in self.words.values())
        return f"answers={self.answers} words={words} noes={self.noes}"
