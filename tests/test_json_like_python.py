"""Gives the same 5000 documents to the reader in json/ and to the json module of Python, and compares every line.

python3 tests/test_json_like_python.py PROGRAM: this is what //json:json_lines builds. unittest does not have it, so it
finds no test here.
"""
from fractions import Fraction
import hashlib
import json
from pathlib import Path
import re
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from security.run_program import run_program

# Bytes that look like chance, and are the same ones each time.
CHANCE = iter(hashlib.shake_128(b"48").digest(4_000_000))
LIST, KEYS, TEXT = "[0" + ",0" * 1023, '{"0":0' + "".join(f',"{key}":0' for key in range(1, 64)), '"' + "é" * 2048
# A document starts as ①, and one of its texts is put in the place of each mark: ① is a value, ② one with nothing inside,
# ③ a character, ④ to ⑥ are the parts of a number, and ⑦ is space.
SHAPES = ["[⑦①⑦]", "[⑦①⑦,⑦①⑦,⑦①⑦]", '{⑦"③a③"⑦:⑦①⑦,⑦"b③"⑦:⑦①⑦,⑦""⑦:⑦①⑦}', '{⑦"\\u0061"⑦:⑦①⑦,⑦"A"⑦:⑦①⑦}', "②"]
TEXTS = {"①": ["②"],
    "②": ["null", "true", "false", "[⑦]", "{⑦}", '"③③③"', '"③"', "④⑤", "-④⑤", "④⑤⑥"] * 5 + [LIST + "]", KEYS + "}", TEXT + '"'],
    "③": ["", " ", "é", "€", "😀", "\x7f", r"\n", r"\"", r"\\", r"\/", r"\b", r"\u0061", r"\u00E9", r"\u0000", r"\ud83d\uDE00"],
    "④": ["0", "7", "42", "100", "42949672"] * 5 + ["9" * 4000], "⑤": ["", ".5", ".394", ".005", ".0049999", ".95", ".96"],
    "⑥": ["e2", "E-3", "e+04"], "⑦": ["", "", "", " ", "\t", "\r", "  "]}
WRONG = [LIST + ",0]", KEYS + ',"a":0}', TEXT + 'a"', "[" * 13 + "]" * 13, "[" * 100000, "[" * 500, '{"a":1,"a":2}', r'{"a":1,"\u0061":2}',
         "01", "1.", ".5", "+1", "1e", "-", "NaN", "-Infinity", "nul", "True", "/**/1", "\ufeff1", "\xa01", "1 1", '"a', '"\t"', "",
         r'"\x"', r'"\u12g4"', r'"\u+123"', r'"\ud800"', r'"\udc00"', r'"\udc00\ud800"', "[1,]", "[,1]", '{"a":1,}']

def one_of(some):
    return some[(next(CHANCE) * 256 + next(CHANCE)) % len(some)]

def put(document, mark, texts):
    first, *rest = document.split(mark)
    return first + "".join(one_of(texts) + part for part in rest)

def line(bent):
    """A right document, or one with a single mistake: a wrong value, a byte that is gone, twice or another one, or a cut."""
    document = "⑦①⑦"
    for _ in range(one_of([0, 2, 3, 3, 4, 4])):
        document = put(document, "①", SHAPES)
    how = one_of(range(7)) if bent else None
    if how in (0, 1, 2):
        document = document.replace("①", "②").replace("②", one_of(WRONG), 1)
    for mark, texts in TEXTS.items():
        document = put(document, mark, texts)
    document = document.encode()
    at = one_of(range(len(document) + 1))
    before, byte, after = document[:at], document[at:at + 1], document[at + 1:]
    other = bytes([one_of(b'\xff\xc0\x80\x00 ,:"[]{}\\0a.-')])
    return {3: before, 4: before + after, 5: before + byte * 2 + after, 6: before + other + after}.get(how, document)

def pairs(found):
    if len(dict(found)) < len(found):
        raise KeyError
    return dict(found)

def hundredths(number):
    found = (Fraction(number) * 200 + 1) // 2
    return f"Some({found})" if "e" not in number.lower() and Fraction(number) >= 0 and found < 2 ** 32 else "None"

def values(key, value, deep=0):
    """Each value as the program prints it. A number is a tuple, so that it is no text."""
    named, most = [], 0
    match value:
        case dict(): kind, named, most = "Object", value.items(), 64
        case list(): kind, named, most = "List", [("", one) for one in value], 1024
        case str(): kind = f"Text {list(value.encode())}"
        case (number,): kind = f"{number} {hundredths(number)}"
        case _: kind = {None: "Null", True: "Truth(true)", False: "Truth(false)"}[value]
    if len(named) > most or most and deep == 12 or max(len(one.encode()) for one in (key, value) if type(one) is str) > 4096:
        raise OverflowError
    inside = [line for name, one in named for line in values(name, one, deep + 1)]
    return [f"{list(key.encode())}: {kind} {len(inside)}", *inside]

def goes_too_deep(text):
    """json/ reads from left to right and says the first thing that it finds, and Python says where it has given up. So this
    looks at the brackets in front of that place. How deep Python itself can go is different in each version of it."""
    deep, deepest = 0, 0
    for mark in re.findall(r'"(?:[^"\\]|\\.)*"|[\[{\]}]', text):
        deep += (mark in "[{") - (mark in "]}")
        deepest = max(deepest, deep)
    return deepest > 12

def python_says(line):
    try:
        shown = values("", json.loads(line.decode(), object_pairs_hook=pairs, parse_int=lambda it: (it,),
                                      parse_float=lambda it: (it,), parse_constant=int))  # `int` refuses NaN and Infinity.
        return "TooMuch" if len(line) > 1048576 or len(shown) > 200000 else ", ".join(shown)
    except json.JSONDecodeError as reason:
        return "TooMuch" if goes_too_deep(reason.doc[:reason.pos]) else "NoJson"
    except (KeyError, OverflowError, RecursionError, ValueError) as reason:
        return {KeyError: "KeyTwice", OverflowError: "TooMuch", RecursionError: "TooMuch"}.get(type(reason), "NoJson")

def main(program):
    sys.set_int_max_str_digits(0)
    large = [[b" " * (1048575 + more) + b"1", ("[" + (LIST + "],") * 195 + "0" + ",0" * (123 + more) + "]").encode()] for more in (0, 1)]
    lines = [one for bent in (False, True) for one in [*large[bent], *(line(bent) for _ in range(2498))]]
    done = run_program([str(Path(program).resolve())], input=b"\n".join(lines), capture_output=True, check=True, timeout=600)
    both = list(zip(lines, map(python_says, lines), done.stdout.decode().splitlines(), strict=True))
    different = [one for one in both if one[1] != one[2]]
    for one in different[:5]:
        print("document: {!r:.300}\n  Python: {:.300}\n  json/:  {:.300}".format(*one))
    refused = {word: sum(one[1] == word for one in both) for word in ("NoJson", "TooMuch", "KeyTwice")}
    print(f"{len(both)} documents, {len(different)} different. Refused by Python: {refused}")
    return 1 if different or min(refused.values()) < 20 or any(one[1] in refused for one in both[:2500]) else 0

if __name__ == "__main__":
    sys.exit(main(sys.argv[1]))
