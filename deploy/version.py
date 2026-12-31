"""Which version may run at home. It gets bytes, numbers and times, and gives an answer or one sentence.

It opens no file, asks no network, starts no program and knows no clock. The caller has looked at the signatures before.
"""
import json
import re
from datetime import datetime
from datetime import timedelta
from datetime import timezone

class Wrong(Exception):
    """One sentence that says what is not right."""

class _Bad(Exception):
    pass

LIMIT = 2147483647
BIG = 9007199254740991
PUT_BACK = "this machine was put back, and the owner has not said from where it goes on"
STAMP = re.compile(r"[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9]{2}:[0-9]{2}:[0-9]{2}Z")
NUMBERS = {"form": (1, 1), "number": (1, LIMIT), "zero": (0, LIMIT), "big": (1, BIG)}
LISTS = {"names": "text", "backs": "number"}
PATTERNS = {
    "text": re.compile(r"(?s).+"),
    "commit": re.compile(r"[0-9a-f]{40}"),
    "tree": re.compile(r"[0-9a-f]{40}"),
    "sha256": re.compile(r"[0-9a-f]{64}"),
    "repo": re.compile(r"[A-Za-z0-9._-]+/[A-Za-z0-9._-]+"),
    "path": re.compile(r"\.github/workflows/[A-Za-z0-9._-]+\.yml"),
}
PART = {"repository": "repo", "commit": "commit", "tree": "tree", "sha256": "sha256"}
TESTED = {"tree": "tree", "checks": "raw"}
VERSION = {
    "form": "form", "epoch": "number", "number": "number", "made": "time", "until": "time",
    "workflow": {"path": "path", "commit": "commit", "sha256": "sha256"},
    "parts": {"programs": PART, "panel": PART},
    "machine": {"from": "number", "to": "number"}, "tested": "raw", "together": "big",
}
NEWEST = {"form": "form", "epoch": "number", "number": "number", "sha256": "sha256", "run": "big", "made": "time"}
TRUST_PART = {"repository": "repo", "id": "big", "checks": "names"}
TRUST = {
    "form": "form", "number": "number", "epoch": "number", "until": "time", "workflow": "path",
    "parts": {"programs": TRUST_PART, "panel": TRUST_PART},
    "auditor": {"repository": "repo", "id": "big", "workflow": "path"},
    "begin": {"generation": "big", "number": "zero", "newest": "time"},
}
COUNTER = {
    "form": "form", "generation": "big", "epoch": "number", "number": "zero",
    "went_back": "backs", "newest": "time", "trust": "number",
}

def _text(value):
    if type(value) is not str or not 1 <= len(value) <= 200:
        raise _Bad("a text is empty, too long or of another kind")

def _number(value, low, high):
    if type(value) is not int or not low <= value <= high:
        raise _Bad("a number is outside its range or of another kind")

def _moment(text):
    if STAMP.fullmatch(text) is None:
        raise _Bad("a time does not have the required form")
    try:
        return datetime.strptime(text, "%Y-%m-%dT%H:%M:%SZ").replace(tzinfo=timezone.utc)
    except ValueError:
        raise _Bad("a time is not a real time") from None

def _list(value, kind):
    if type(value) is not list:
        raise _Bad("a list is of another kind")
    for item in value:
        _kind(item, kind)
    if len(set(value)) != len(value):
        raise _Bad("something stands twice in a list")

def _kind(value, kind):
    if kind in NUMBERS:
        _number(value, *NUMBERS[kind])
    elif kind in LISTS:
        _list(value, LISTS[kind])
    elif kind != "raw":
        _text(value)
        if kind == "time":
            _moment(value)
        elif PATTERNS[kind].fullmatch(value) is None:
            raise _Bad("a text does not have the required form")

def _object(value, fields):
    if type(value) is not dict or set(value) != set(fields):
        raise _Bad("the fields are not exactly the expected ones")
    for name, kind in fields.items():
        if type(kind) is dict:
            _object(value[name], kind)
        else:
            _kind(value[name], kind)

def _pairs(pairs):
    result = {}
    for key, value in pairs:
        if key in result:
            raise _Bad("a word stands twice in one object")
        result[key] = value
    return result

def _json(data):
    if type(data) is not bytes or len(data) > 65536:
        raise _Bad("the input is not bytes of the allowed size")
    try:
        return json.loads(data.decode("utf-8"), object_pairs_hook=_pairs)
    except (ValueError, RecursionError):
        raise _Bad("the input is not UTF-8 JSON") from None

def _read(data, label, schema, more=None):
    try:
        value = _json(data)
        _object(value, schema)
        if more is not None:
            more(value)
        return value
    except _Bad as exc:
        raise Wrong(label + ": " + str(exc)) from None

def _version_more(value):
    parts = (value["parts"]["programs"], value["parts"]["panel"])
    repositories = tuple(part["repository"] for part in parts)
    if repositories[0] == repositories[1]:
        raise _Bad("the parts must come from different repositories")
    if value["machine"]["from"] > value["machine"]["to"]:
        raise _Bad("the machine forms are not in order")
    made = _moment(value["made"])
    until = _moment(value["until"])
    if until <= made:
        raise _Bad("the end is not later than the making")
    if until - made > timedelta(days=30):
        raise _Bad("the version is valid for too long")
    tested = value["tested"]
    if type(tested) is not dict or set(tested) != set(repositories):
        raise _Bad("the tested repositories are not the part repositories")
    for part in parts:
        repository = part["repository"]
        entry = tested[repository]
        _object(entry, TESTED)
        checks = entry["checks"]
        if type(checks) is not dict or not checks:
            raise _Bad("the checks are not a nonempty object")
        for name, job in checks.items():
            _text(name)
            _number(job, 1, BIG)
        if entry["tree"] != part["tree"]:
            raise Wrong(f"the checks of {repository} have looked at another tree")

def _trust_more(value):
    objects = [value["parts"]["programs"], value["parts"]["panel"], value["auditor"]]
    if len({item["repository"] for item in objects}) != 3:
        raise _Bad("the repositories are not different")
    if len({item["id"] for item in objects}) != 3:
        raise _Bad("the repository numbers are not different")
    if not all(part["checks"] for part in value["parts"].values()):
        raise _Bad("a part has no check")

def _counter_more(value):
    if any(number > value["number"] for number in value["went_back"]):
        raise _Bad("a number in the list is too great")

def read_version(data):
    return _read(data, "version.json is not right", VERSION, _version_more)

def read_newest(data):
    return _read(data, "the word about the newest version is not right", NEWEST)

def read_trust(data):
    return _read(data, "trust.json is not right", TRUST, _trust_more)

def read_counter(data):
    return _read(data, "the counter is not right", COUNTER, _counter_more)

def _copy(counter):
    return {**counter, "went_back": list(counter["went_back"])}

def both(one, other):
    counters = [item for item in (one, other) if item is not None]
    if not counters:
        return None
    epoch = max(item["epoch"] for item in counters)
    same = [item for item in counters if item["epoch"] == epoch]
    return {
        "form": 1, "generation": max(item["generation"] for item in counters), "epoch": epoch,
        "number": max(item["number"] for item in same),
        "went_back": sorted({number for item in same for number in item["went_back"]}),
        "newest": max(item["newest"] for item in counters), "trust": max(item["trust"] for item in counters),
    }

def goes_on(counter, trust):
    begin = trust["begin"]
    new = {
        "form": 1, "generation": begin["generation"], "epoch": trust["epoch"], "number": begin["number"],
        "went_back": [], "newest": begin["newest"], "trust": trust["number"],
    }
    if counter is None:
        return new
    if begin["generation"] <= counter["generation"] or counter["epoch"] > trust["epoch"]:
        return _copy(counter)
    return both(counter, new)

def _ok(condition, sentence):
    if not condition:
        raise Wrong(sentence)

def may_offer(version, checksum, newest, trust, counter, generation, now):
    _ok(generation == counter["generation"], PUT_BACK)
    _ok(trust["number"] >= counter["trust"], "trust.json is older than the one that was here")
    _ok(now <= _moment(trust["until"]), "trust.json has ended")
    _ok(_moment(newest["made"]) - now <= timedelta(minutes=10), "the clock is earlier than a signed word")
    _ok(_moment(counter["newest"]) - now <= timedelta(minutes=10), "the clock is earlier than a signed word")
    if _moment(newest["made"]) < _moment(counter["newest"]):
        raise Wrong("the word about the newest version is older than one that was here")
    _ok(now - _moment(newest["made"]) <= timedelta(days=3),
        "the word about the newest version is more than three days old")
    _ok(counter["epoch"] <= trust["epoch"], "this epoch is over")
    epochs = newest["epoch"] == trust["epoch"] and version["epoch"] == trust["epoch"]
    _ok(epochs, "this version belongs to another epoch")
    current = version["number"] == newest["number"] and checksum == newest["sha256"]
    current = current and version["together"] == newest["run"]
    _ok(current, "this is not the newest version")
    newer = version["epoch"] != counter["epoch"] or version["number"] > counter["number"]
    _ok(newer, "this version is not newer than one that was here")
    if now > _moment(version["until"]):
        raise Wrong("this version could only be taken until " + version["until"])
    _ok(_moment(version["made"]) - now <= timedelta(minutes=10), "this version comes from tomorrow")
    origin = version["workflow"]["path"] == trust["workflow"]
    for name in ("programs", "panel"):
        wanted = trust["parts"][name]
        origin = origin and version["parts"][name]["repository"] == wanted["repository"]
    _ok(origin, "this version was made somewhere else")
    for name in ("programs", "panel"):
        wanted = trust["parts"][name]
        repository = wanted["repository"]
        for check in wanted["checks"]:
            if check not in version["tested"][repository]["checks"]:
                raise Wrong(f"the check {check} has not looked at {repository}")

def may_start(number, said, version, checksum, newest, trust, counter, generation, now):
    _ok(number == version["number"] and said == checksum, "the yes is for another version")
    may_offer(version, checksum, newest, trust, counter, generation, now)

def may_go_back(version, trust, counter, generation):
    _ok(generation == counter["generation"], PUT_BACK)
    epochs = version["epoch"] == trust["epoch"] and version["epoch"] == counter["epoch"]
    _ok(epochs, "this version belongs to another epoch")
    _ok(version["number"] not in counter["went_back"], "this version was not well here")
    _ok(version["number"] <= counter["number"], "this version never ran here")

def taken(version, newest, trust, counter):
    return {
        "form": 1, "generation": counter["generation"],
        "epoch": version["epoch"], "number": version["number"],
        "went_back": list(counter["went_back"]) if counter["epoch"] == version["epoch"] else [],
        "newest": max(newest["made"], counter["newest"]), "trust": max(trust["number"], counter["trust"]),
    }

def not_well(version, counter):
    result = _copy(counter)
    if result["epoch"] == version["epoch"] and version["number"] not in result["went_back"]:
        result["went_back"] = sorted(result["went_back"] + [version["number"]])
    return result

def write_counter(counter):
    text = json.dumps(counter, sort_keys=True, separators=(",", ":"))
    return (text + "\n").encode("utf-8")
