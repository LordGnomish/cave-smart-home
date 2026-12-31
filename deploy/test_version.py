"""deploy/version.py: the four files that it reads, and the answers that it gives."""
import copy
import json
import unittest
from datetime import datetime

from deploy import version

TREE_A = "1" * 40
TREE_B = "2" * 40
COMMIT = "3" * 40
CHECKSUM = "4" * 64
LIMIT = 2147483647
BIG = 9007199254740991
VERSION = {
    "form": 1, "epoch": 1, "number": 57, "made": "2027-01-04T03:12:00Z", "until": "2027-02-03T03:12:00Z",
    "workflow": {"path": ".github/workflows/release.yml", "commit": COMMIT, "sha256": CHECKSUM},
    "parts": {
        "programs": {"repository": "owner/programs", "commit": COMMIT, "tree": TREE_A, "sha256": CHECKSUM},
        "panel": {"repository": "owner/panel", "commit": COMMIT, "tree": TREE_B, "sha256": CHECKSUM},
    },
    "machine": {"from": 3, "to": 4}, "together": 53003353651,
    "tested": {
        "owner/programs": {"tree": TREE_A, "checks": {"build": 164126811536, "gates": 164126811537}},
        "owner/panel": {"tree": TREE_B, "checks": {"gates": 164126811538}},
    },
}
NEWEST = {
    "form": 1, "epoch": 1, "number": 57, "sha256": CHECKSUM, "run": 53003353651, "made": "2027-01-05T02:00:00Z",
}
TRUST = {
    "form": 1, "number": 4, "epoch": 1, "until": "2028-01-01T00:00:00Z", "workflow": ".github/workflows/release.yml",
    "parts": {
        "programs": {"repository": "owner/programs", "id": 1001, "checks": ["build", "gates"]},
        "panel": {"repository": "owner/panel", "id": 1002, "checks": ["gates"]},
    },
    "auditor": {"repository": "auditor/yes", "id": 2001, "workflow": ".github/workflows/yes.yml"},
    "begin": {"generation": 2, "number": 56, "newest": "2027-01-04T02:00:00Z"},
}
COUNTER = {
    "form": 1, "generation": 2, "epoch": 1, "number": 56, "went_back": [54], "newest": "2027-01-04T02:00:00Z",
    "trust": 4,
}
GOOD = {
    "version": VERSION, "checksum": CHECKSUM, "newest": NEWEST, "trust": TRUST, "counter": COUNTER,
    "generation": 2, "now": "2027-01-05T12:00:00Z",
}
FILES = {
    "version": "version.json", "newest": "the word about the newest version", "trust": "trust.json",
    "counter": "the counter",
}
GONE = object()
TIMES = ["2027-01-04T03:12:00", "2027-02-30T03:12:00Z", "2027-01-04T03:12:00.5Z", "2027-01-04T24:00:00Z",
         "2027-1-4T3:12:00Z"]
NAMES = ["owner", "a/b/c", "owner/a b", "owner/" + "x" * 195]
FLOWS = [".github/other/a.yml", ".github/workflows/a/b.yml", ".github/workflows/a.yaml",
         ".github/workflows/" + "x" * 180 + ".yml"]
COMMITS = ["3" * 39, "3" * 41, "A" * 40]
WRONG = {
    "made": TIMES, "until": TIMES, "newest": TIMES, "repository": NAMES, "path": FLOWS, "workflow": FLOWS,
    "commit": COMMITS, "tree": COMMITS, "sha256": ["4" * 63, "4" * 65, "A" * 64],
}
LARGE = ("together", "run", "id", "generation")

PUT_BACK = "this machine was put back, and the owner has not said from where it goes on"
EPOCH = "this version belongs to another epoch"
NOT_NEWER = "this version is not newer than one that was here"
UNTIL = "this version could only be taken until 2027-01-06T00:00:00Z"
YES = "the yes is for another version"
OTHER_FLOW = {"version": {"workflow": {"path": ".github/workflows/other.yml"}}}
ONE_CHECK_MORE = {"trust": {"parts": {"panel": {"checks": ["gates", "x"]}}}}
TOO_LATE = {"version": {"until": "2027-01-06T00:00:00Z"}, "now": "2027-01-06T00:00:01Z"}
# Each row of a table from the top: what it says, every change that makes it say so, and what is wrong in the row below.
# Both together say the first one. A version that is too late cannot come from tomorrow, so there it is one row further.
OFFER = [
    (PUT_BACK, [{"generation": None}, {"generation": 3}, {"generation": 1}], {"trust": {"number": 3}}),
    ("trust.json is older than the one that was here", [{"trust": {"number": 3}}], {"now": "2028-01-01T00:00:01Z"}),
    ("trust.json has ended", [{"now": "2028-01-01T00:00:01Z"}], {"newest": {"made": "2030-01-01T00:00:00Z"}}),
    ("the clock is earlier than a signed word",
     [{"now": "2027-01-05T01:49:59Z"}, {"counter": {"newest": "2027-01-05T12:10:01Z"}}],
     {"newest": {"made": "2027-01-04T01:59:59Z"}}),
    ("the word about the newest version is older than one that was here",
     [{"newest": {"made": "2027-01-04T01:59:59Z"}}], {"now": "2027-01-08T02:00:01Z"}),
    ("the word about the newest version is more than three days old", [{"now": "2027-01-08T02:00:01Z"}],
     {"counter": {"epoch": 2}}),
    ("this epoch is over", [{"counter": {"epoch": 2}}], {"version": {"epoch": 3}}),
    (EPOCH, [{"version": {"epoch": 2}}, {"newest": {"epoch": 2}}], {"version": {"number": 58}}),
    ("this is not the newest version",
     [{"version": {"number": 58}}, {"checksum": "0" * 64}, {"newest": {"run": 5}}], {"version": {"number": 56}}),
    (NOT_NEWER, [{"version": {"number": 56}, "newest": {"number": 56}}], TOO_LATE),
    (UNTIL, [TOO_LATE], OTHER_FLOW),
    ("this version comes from tomorrow", [{"newest": {"made": "2027-01-04T02:00:00Z"}, "now": "2027-01-04T03:01:59Z"}],
     OTHER_FLOW),
    ("this version was made somewhere else",
     [OTHER_FLOW, {"trust": {"parts": {"panel": {"repository": "owner/other"}}}},
      {"trust": {"parts": {"programs": {"repository": "owner/other"}}}}], ONE_CHECK_MORE),
    ("the check y has not looked at owner/programs",
     [{"trust": {"parts": {"programs": {"checks": ["build", "y", "x"]}}}}], ONE_CHECK_MORE),
    ("the check x has not looked at owner/panel", [ONE_CHECK_MORE], {}),
    (None, [
        {}, {"now": "2027-01-05T01:50:00Z"}, {"now": "2027-01-08T02:00:00Z"},
        {"now": "2028-01-01T00:00:00Z", "newest": {"made": "2028-01-01T00:00:00Z"},
         "version": {"made": "2027-12-20T00:00:00Z", "until": "2028-01-01T00:00:00Z"}},
        {"counter": {"newest": "2027-01-05T12:10:00Z"}, "newest": {"made": "2027-01-05T12:10:00Z"}},
        {"trust": {"epoch": 2}, "version": {"epoch": 2, "number": 5}, "newest": {"epoch": 2, "number": 5}},
        {"newest": {"made": "2027-01-04T02:00:00Z"}, "now": "2027-01-04T03:02:00Z"}], {}),
]
GO_BACK = [
    (PUT_BACK, [{"generation": None}, {"generation": 3}], {"version": {"epoch": 2}}),
    (EPOCH, [{"version": {"epoch": 2}}, {"trust": {"epoch": 2}}, {"trust": {"epoch": 2}, "version": {"epoch": 2}}],
     {"version": {"number": 54}}),
    ("this version was not well here", [{"version": {"number": 54}}], {}),
    ("this version never ran here", [{}], {}),
    (None, [{"version": {"number": 56}}, {"version": {"number": 55, "until": "2027-01-04T04:00:00Z"}}], {}),
]


def read(file, value):
    data = value if isinstance(value, bytes) else json.dumps(value).encode()
    return getattr(version, f"read_{file}")(data)

def put(base, changes):
    """A copy with these changes. A change of an object changes only what it names."""
    new = copy.deepcopy(base)
    for name, value in changes.items():
        new[name] = put(new.get(name, {}), value) if isinstance(value, dict) else value
    return new

def put_at(base, path, value):
    """The same with this value at the place a.b.c, or without what stands there."""
    name, _, inside = path.partition(".")
    if inside:
        return {**base, name: put_at(base[name], inside, value)}
    rest = {other: one for other, one in base.items() if other != name}
    return rest if value is GONE else {**rest, name: value}

def fields(value, outside=""):
    """Each field and what stands in it, also further inside, but not the checks: one more or less can be right."""
    for name, inside in value.items():
        yield outside + name, inside
        if isinstance(inside, dict) and name != "checks":
            yield from fields(inside, outside + name + ".")

def wrong_values(path, value):
    name = path.split(".")[-1]
    if type(value) is int:
        most = BIG if name in LARGE else 1 if name == "form" else LIMIT
        return [GONE, True, 1.0, "1", -1, most + 1] + [0] * (path != "begin.number")
    return [GONE, 5, "", *(WRONG[name] if isinstance(value, str) else [])]


class Reads(unittest.TestCase):
    def refused(self, file, value):
        with self.assertRaises(version.Wrong) as caught:
            read(file, value)
        said = str(caught.exception)
        self.assertRegex(said, f"^{FILES[file]} is not right: [A-Za-z0-9 ,-]+$")
        for _, word in fields(GOOD[file]):
            self.assertFalse(isinstance(word, str) and word in said, said)

    def test_every_field(self):
        for file in FILES:
            good = GOOD[file]
            self.assertEqual(read(file, good), good)
            for path, value in fields(good):
                for wrong in wrong_values(path, value):
                    with self.subTest(file, path=path, wrong="gone" if wrong is GONE else wrong):
                        self.refused(file, put_at(good, path, wrong))
                if isinstance(value, dict) and not path.endswith("checks"):
                    with self.subTest(file, one_more_in=path):
                        self.refused(file, put_at(good, path + ".more", 1))

    def test_what_is_no_right_json(self):
        for file in FILES:
            data = json.dumps(GOOD[file]).encode()
            cases = {
                "one field more": {**GOOD[file], "more": 1}, "a word twice": data.replace(b"{", b'{"form": 1, ', 1),
                "too large": data + b" " * (65537 - len(data)), "no UTF-8": data + b"\xff", "a list": [GOOD[file]],
                "nothing": b"", "60000 brackets": b"[" * 60000,
            }
            for name, wrong in cases.items():
                with self.subTest(file, case=name):
                    self.refused(file, wrong)
            read(file, data + b" " * (65536 - len(data)))

    def test_what_is_wrong_in_one_file_only(self):
        one_repository = put(VERSION, {"parts": {"panel": {"repository": "owner/programs", "tree": TREE_A}}})
        cases = [
            ("version", put_at(one_repository, "tested.owner/panel", GONE)),
            ("version", json.dumps(VERSION).replace("owner/panel", "a/b/c").encode()),
            ("trust", put_at(TRUST, "auditor.repository", "owner/panel")), ("trust", put_at(TRUST, "auditor.id", 1001)),
        ]
        for file, path, *values in (
                ("version", "machine.from", 5),
                ("version", "until", "2027-01-04T03:11:59Z", VERSION["made"], "2027-02-03T03:12:01Z"),
                ("version", "tested.owner/panel.checks", {}, {"gates": 0}, {"gates": True}, {"gates": BIG + 1}, {"": 1},
                 {"x" * 201: 1}, ["gates"]),
                ("trust", "parts.panel.checks", [], ["gates", "gates"], [""], ["x" * 201], [5], {"gates": 1}),
                ("counter", "went_back", [54, 54], [57], [0], [True], ["54"], {})):
            cases += [(file, put_at(GOOD[file], path, value)) for value in values]
        for file, wrong in cases:
            with self.subTest(file, wrong=wrong):
                self.refused(file, wrong)

    def test_what_is_just_still_right(self):
        cases = [
            ("version", "tested.owner/programs.checks", {"x" * 200: BIG}), ("version", "together", BIG),
            ("version", "machine.from", 4), ("version", "number", LIMIT), ("newest", "run", BIG),
            ("trust", "begin.number", 0), ("trust", "auditor.id", BIG), ("trust", "begin.generation", BIG),
            ("counter", "generation", BIG), ("counter", "went_back", []), ("counter", "went_back", [56, 1]),
        ]
        for file, path, value in cases:
            with self.subTest(file, path=path):
                read(file, put_at(GOOD[file], path, value))
        read("counter", put(COUNTER, {"number": 0, "went_back": []}))

    def test_checks_of_another_tree(self):
        for part, tree in (("programs", TREE_B), ("panel", TREE_A)):
            with self.assertRaisesRegex(version.Wrong, f"^the checks of owner/{part} have looked at another tree$"):
                read("version", put_at(VERSION, f"tested.owner/{part}.tree", tree))


class Answers(unittest.TestCase):
    def says(self, name, changes, *yes):
        """The sentence, or None when it is right. What was given in has to stay as it was."""
        given = put(GOOD, changes)
        one, newest, trust, counter = (read(file, given[file]) for file in FILES)
        counter = version.goes_on(counter, trust)
        words = [one, trust, counter, given["generation"]]
        if name != "may_go_back":
            now = datetime.fromisoformat(given["now"])
            words = [*yes, one, given["checksum"], newest, trust, counter, given["generation"], now]
        before = copy.deepcopy(words)
        try:
            said = getattr(version, name)(*words)
        except version.Wrong as wrong:
            said = str(wrong)
        self.assertEqual(words, before)
        return said

    def test_tables(self):
        for name, table in (("may_offer", OFFER), ("may_go_back", GO_BACK)):
            for sentence, changes, below in table:
                for change in [*changes, put(changes[-1], below)]:
                    with self.subTest(name, sentence=sentence, change=change):
                        self.assertEqual(self.says(name, change), sentence)

    def test_the_yes_of_the_owner(self):
        for number, checksum, change, sentence in (
                (57, CHECKSUM, {}, None), (58, CHECKSUM, {}, YES), (57, "0" * 64, {}, YES),
                (57, CHECKSUM, TOO_LATE, UNTIL), (58, CHECKSUM, {"generation": None}, YES)):
            with self.subTest(number=number, checksum=checksum, change=change):
                self.assertEqual(self.says("may_start", change, number, checksum), sentence)

    def test_where_it_goes_on(self):
        new = {"generation": 3, "number": 50, "newest": "2027-01-03T00:00:00Z"}
        cases = [
            ("no counter", None, {}, put(COUNTER, {"went_back": []})),
            ("the same generation", COUNTER, {"number": 9, "epoch": 2, "begin": {"number": 99}}, COUNTER),
            ("a smaller one", COUNTER, {"number": 9, "begin": {"generation": 1, "number": 99}}, COUNTER),
            ("a counter of a later epoch", put(COUNTER, {"epoch": 2}), {"begin": new}, put(COUNTER, {"epoch": 2})),
            ("less than here", COUNTER, {"number": 3, "begin": new}, put(COUNTER, {"generation": 3})),
            ("more than here", COUNTER, {"number": 9, "begin": {**new, "number": 60, "newest": "2027-01-06T00:00:00Z"}},
             put(COUNTER, {"generation": 3, "number": 60, "newest": "2027-01-06T00:00:00Z", "trust": 9})),
            ("a new epoch", COUNTER, {"epoch": 2, "begin": new},
             put(COUNTER, {"generation": 3, "epoch": 2, "number": 50, "went_back": []})),
        ]
        for case, counter, changes, expected in cases:
            with self.subTest(case):
                self.assertEqual(version.goes_on(counter, put(TRUST, changes)), expected)

    def test_a_machine_that_was_put_back(self):
        last_week = {"generation": 3, "counter": version.both(COUNTER, COUNTER)}
        self.assertEqual(self.says("may_offer", last_week), PUT_BACK)
        self.assertEqual(self.says("may_go_back", {**last_week, "version": {"number": 55}}), PUT_BACK)
        signed = {**last_week, "trust": {"number": 5, "begin": {"generation": 3, "number": 56}}}
        self.assertIsNone(self.says("may_offer", signed))
        signed.update({"version": {"number": 56}, "newest": {"number": 56}})
        self.assertEqual(self.says("may_offer", signed), NOT_NEWER)

    def test_taken(self):
        ahead = {"newest": "2027-01-06T00:00:00Z", "trust": 9}
        cases = [
            ("the next one", {}, {}, {"number": 57, "newest": NEWEST["made"], "trust": 5}),
            ("a new epoch", {"epoch": 2, "number": 3}, {"generation": 7},
             {"generation": 7, "epoch": 2, "number": 3, "went_back": [], "newest": NEWEST["made"], "trust": 5}),
            ("the counter has seen more", {}, ahead, {"number": 57, **ahead}),
        ]
        for case, one, counter, expected in cases:
            with self.subTest(case):
                given = [put(VERSION, one), put(NEWEST, {}), put(TRUST, {"number": 5}), put(COUNTER, counter)]
                before = copy.deepcopy(given)
                self.assertEqual(version.taken(*given), put(COUNTER, expected))
                self.assertEqual(given, before)

    def test_not_well(self):
        for one, went_back in (({"number": 55}, [54, 55]), ({"number": 9}, [9, 54]), ({"number": 54}, [54]),
                               ({"number": 55, "epoch": 2}, [54])):
            with self.subTest(one=one):
                counter = put(COUNTER, {})
                self.assertEqual(version.not_well(put(VERSION, one), counter), put(COUNTER, {"went_back": went_back}))
                self.assertEqual(counter, COUNTER)

    def test_both_places(self):
        later = "2027-01-06T00:00:00Z"
        cases = [
            ("one of them is not there", COUNTER, None, {}),
            ("each has something greater", put(COUNTER, {"generation": 3, "newest": later}),
             put(COUNTER, {"number": 58, "trust": 5}), {"generation": 3, "number": 58, "newest": later, "trust": 5}),
            ("other lists", put(COUNTER, {"went_back": [54, 8]}), put(COUNTER, {"went_back": [54, 7]}),
             {"went_back": [7, 8, 54]}),
            ("another epoch", COUNTER, put(COUNTER, {"epoch": 2, "number": 10, "went_back": [7]}),
             {"epoch": 2, "number": 10, "went_back": [7]}),
        ]
        for case, one, other, expected in cases:
            with self.subTest(case):
                self.assertEqual(version.both(one, other), put(COUNTER, expected))
                self.assertEqual(version.both(other, one), put(COUNTER, expected))
        self.assertIsNone(version.both(None, None))

    def test_the_file_of_the_counter(self):
        data = version.write_counter(COUNTER)
        self.assertEqual(version.read_counter(data), COUNTER)
        self.assertEqual(data[-2:], b"}\n")
        self.assertEqual(list(json.loads(data)), sorted(COUNTER))
