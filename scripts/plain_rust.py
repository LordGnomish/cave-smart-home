#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Make the stable-Rust decisions from their proved sources, without rustfmt.

Usage: plain_rust.py [--root FOLDER] make | check | names FILE

The token reader, balanced-bracket reading, and removal of source spans are
adapted from cave-home/tools/rattle/plain_rust.py. This version keeps the
source layout, copies .rs inputs verbatim, and refuses constructs it does not
know instead of removing them.
"""

import os
import pathlib
import re
import sys
import tempfile
from dataclasses import dataclass


DERIVES = {"Clone", "Copy", "PartialEq", "Eq", "PartialOrd", "Ord", "Hash", "Debug"}
REFUSED_WORDS = {"requires", "panics_only_if", "total_if"}
PROOF_SIGNS = set("≡≢→×λ∷¬≤≥⊎ℕℤ⊤⊥∀∃∧∨⊢⊨")
OPENS = {"{": "}", "(": ")", "[": "]"}
CLOSES = {close: open_ for open_, close in OPENS.items()}
LIST = "decisions/made.list"
HEADER = "// Made from {source} by scripts/plain_rust.py. Change that file, not this one.\n"

TOKEN = re.compile(
    r"""
      (?P<comment>//[^\n]*)
    | (?P<space>\s+)
    | (?P<text>(?:b|c)?r(?P<hashes>\#*)".*?"(?P=hashes)
              |(?:b|c)?"(?:\\.|[^"\\])*")
    | (?P<letter>b?'(?:\\(?:x[0-9a-fA-F]{2}|u\{[0-9a-fA-F_]+\}|.)|[^'\\\n])')
    | (?P<lifetime>'[A-Za-z_]\w*)
    | (?P<word>[A-Za-z_]\w*)
    | (?P<number>[0-9][\w]*(?:\.[0-9][\w]*)?)
    | (?P<sign>::|->|=>|\.\.=|\.\.|&&|\|\||==|!=|<=|>=|[-+*/%^&|]?=|.)
    """,
    re.VERBOSE | re.DOTALL,
)


@dataclass(frozen=True)
class Token:
    kind: str
    text: str
    start: int
    end: int


@dataclass(frozen=True)
class Attribute:
    name: str
    first: int
    last: int
    start: int
    end: int
    remove: bool


@dataclass(frozen=True)
class Entry:
    from_name: str
    to_name: str
    source: pathlib.Path
    target: pathlib.Path


class Refused(Exception):
    def __init__(self, line, message):
        self.line = line
        super().__init__(message)


class ListError(Exception):
    pass


def fail(text, at, message):
    raise Refused(text.count("\n", 0, at) + 1, message)


def tokens_of(text):
    tokens = []
    at = 0
    while at < len(text):
        if text.startswith("/*", at):
            fail(text, at, "a comment is written with //, not /*")
        match = TOKEN.match(text, at)
        if match is None:
            fail(text, at, "this text cannot be read")
        kind = match.lastgroup
        if kind == "hashes":
            kind = "text"
        piece = match.group()
        tokens.append(Token(kind, piece, at, match.end()))
        at = match.end()
    return tokens


def matching_brackets(text, code):
    pairs = {}
    waiting = []
    for index, token in enumerate(code):
        if token.text in OPENS:
            waiting.append((token.text, index))
        elif token.text in CLOSES:
            if not waiting or waiting[-1][0] != CLOSES[token.text]:
                fail(text, token.start, "a bracket is not matched")
            _, opening = waiting.pop()
            pairs[opening] = index
    if waiting:
        _, opening = waiting[-1]
        fail(text, code[opening].start, "a bracket is not closed")
    return pairs, {close: open_ for open_, close in pairs.items()}


def attributes_of(text, code, pairs):
    attributes = []
    for first, token in enumerate(code):
        if token.text != "#":
            continue
        cursor = first + 1
        inner = False
        if cursor < len(code) and code[cursor].text == "!":
            inner = True
            cursor += 1
        if cursor >= len(code) or code[cursor].text != "[":
            continue
        opening = cursor
        closing = pairs[opening]
        if opening + 1 >= closing or code[opening + 1].kind != "word":
            fail(text, token.start, "this attribute is not known")
        name = code[opening + 1].text
        simple = closing == opening + 2
        remove = False

        if name in {"total", "test", "must_use"}:
            if inner or not simple:
                fail(text, token.start, f"#{name} has a form that is not known")
            remove = name == "total"
        elif name == "derive":
            parenthesis = opening + 2
            if inner or parenthesis >= closing or code[parenthesis].text != "(":
                fail(text, token.start, "this derive is not known")
            if pairs.get(parenthesis) != closing - 1:
                fail(text, token.start, "this derive is not known")
            item = parenthesis + 1
            while item < closing - 1:
                derived = code[item]
                if derived.kind != "word" or derived.text not in DERIVES:
                    fail(text, derived.start, f"this derive is not allowed: {derived.text}")
                item += 1
                if item < closing - 1:
                    if code[item].text != ",":
                        fail(text, code[item].start, "this derive is not known")
                    item += 1
        elif name == "cfg":
            form = [part.text for part in code[opening + 1:closing]]
            if inner or form != ["cfg", "(", "test", ")"]:
                fail(text, token.start, "only #[cfg(test)] is known")
        elif name == "targets":
            parenthesis = opening + 2
            if not inner or parenthesis >= closing or code[parenthesis].text != "(":
                fail(text, token.start, "only #![targets(...)] is known")
            if pairs.get(parenthesis) != closing - 1:
                fail(text, token.start, "only #![targets(...)] is known")
            remove = True
        else:
            fail(text, token.start, f"the attribute {name!r} is not known")

        attributes.append(Attribute(
            name, first, closing, token.start, code[closing].end, remove
        ))
    return attributes


def function_attributes(code, index, by_end, reverse):
    cursor = index - 1
    while cursor >= 0:
        token = code[cursor]
        if token.kind == "text" and cursor > 0 and code[cursor - 1].text == "extern":
            cursor -= 2
            continue
        if token.text in {"pub", "const", "async", "unsafe", "extern", "default"}:
            cursor -= 1
            continue
        if token.text == ")" and cursor in reverse:
            opening = reverse[cursor]
            if opening > 0 and code[opening - 1].text == "pub":
                cursor = opening - 2
                continue
        break
    found = []
    while cursor >= 0 and cursor in by_end:
        attribute = by_end[cursor]
        found.append(attribute)
        cursor = attribute.first - 1
    return found


def functions_of(text, code, pairs, reverse, attributes):
    by_end = {attribute.last: attribute for attribute in attributes}
    promises = {}
    bodies = []
    for index, token in enumerate(code):
        if token.text != "fn" or index + 1 >= len(code):
            continue
        if code[index + 1].kind != "word":
            continue  # A function-pointer type, not a function definition.
        marks = {a.name for a in function_attributes(code, index, by_end, reverse)}
        if not {"total", "test"} & marks:
            fail(text, token.start, "a function needs #[total] or #[test]")
        cursor = index + 2
        while cursor < len(code):
            piece = code[cursor].text
            if piece in {"(", "["}:
                cursor = pairs[cursor] + 1
                continue
            if piece == "ensures":
                if cursor + 1 >= len(code) or code[cursor + 1].kind != "word":
                    fail(text, code[cursor].start, "a promise after ensures needs a name")
                opening = cursor + 2
                if opening >= len(code) or code[opening].text != "{":
                    fail(text, code[cursor].start, "a named promise needs braces")
                closing = pairs[opening]
                after = closing + 1
                if after >= len(code) or code[after].text not in {"ensures", "{"}:
                    fail(text, code[cursor].start, "a promise is not before a function body")
                promises[cursor] = (closing, code[cursor].start, code[closing].end)
                cursor = after
                continue
            if piece == "{":
                bodies.append((code[cursor].start, code[pairs[cursor]].start))
                break
            if piece == ";":
                break
            cursor += 1
        else:
            fail(text, token.start, "the function has no body")
    return promises, bodies


def ghost_semicolon(text, code, pairs, index):
    message = "only ghost { from X use A, B }; outside functions is known"
    opening = index + 1
    if opening >= len(code) or code[opening].text != "{":
        fail(text, code[index].start, message)
    closing = pairs[opening]
    cursor = opening + 1

    def take(word):
        nonlocal cursor
        if cursor < closing and code[cursor].text == word:
            cursor += 1
            return True
        return False

    def take_name():
        nonlocal cursor
        if cursor < closing and code[cursor].kind == "word":
            cursor += 1
            return True
        return False

    valid = take("from") and take_name()
    while valid and cursor < closing and code[cursor].text in {".", "::"}:
        cursor += 1
        valid = take_name()
    valid = valid and take("use") and take_name()
    while valid and cursor < closing and code[cursor].text == ",":
        cursor += 1
        valid = take_name()
    if not valid or cursor != closing:
        fail(text, code[index].start, message)
    if closing + 1 >= len(code) or code[closing + 1].text != ";":
        fail(text, code[index].start, message)
    return closing + 1


def leave_out(text, start, end):
    line_start = text.rfind("\n", 0, start) + 1
    line_end = text.find("\n", end)
    if line_end < 0:
        line_end = len(text)
    if not text[line_start:start].strip() and not text[end:line_end].strip():
        return line_start, min(line_end + 1, len(text))
    while start > line_start and text[start - 1] in " \t":
        start -= 1
    return start, end


def changed(text, edits):
    """The text with something else in the place of each span. A span inside of one that was changed before is gone with it."""
    kept = []
    at = 0
    for start, end, instead in sorted(edits):
        if end <= at and start < at:
            continue
        start = max(start, at)
        kept.append(text[at:start] + instead)
        at = end
    kept.append(text[at:])
    return "".join(kept)


def paths_into(libraries, code):
    """Where a path begins with another proved library. In plain Rust that is a module beside this one, so it needs crate::."""
    before = [""] + [token.text for token in code]
    after = [token.text for token in code[1:]] + [""]
    return [
        (token.start, token.start, "crate::")
        for token, left, right in zip(code, before, after, strict=False)
        if token.text in libraries and right == "::" and left != "::"
    ]


def plain_rt(text, libraries=frozenset()):
    tokens = tokens_of(text)
    code = [token for token in tokens if token.kind not in {"space", "comment"}]
    pairs, reverse = matching_brackets(text, code)
    attributes = attributes_of(text, code, pairs)
    promises, bodies = functions_of(text, code, pairs, reverse, attributes)
    by_start = {attribute.first: attribute for attribute in attributes}
    spans = [
        leave_out(text, attribute.start, attribute.end)
        for attribute in attributes if attribute.remove
    ]
    instead = paths_into(libraries, code)

    index = 0
    while index < len(code):
        if index in by_start:
            index = by_start[index].last + 1
            continue
        if index in promises:
            closing, start, end = promises[index]
            spans.append(leave_out(text, start, end))
            index = closing + 1
            continue
        token = code[index]
        piece = token.text
        if piece in REFUSED_WORDS:
            fail(text, token.start, f"{piece} is refused")
        if piece == "ensures":
            fail(text, token.start, "ensures is not a named promise before a function body")
        if piece == "ghost":
            if any(opening < token.start < closing for opening, closing in bodies):
                fail(text, token.start, "a ghost inside a function is refused")
            semicolon = ghost_semicolon(text, code, pairs, index)
            spans.append(leave_out(text, token.start, code[semicolon].end))
            index = semicolon + 1
            continue
        if piece in {"prove", "macro_rules"}:
            if index + 1 < len(code) and code[index + 1].text == "!":
                fail(text, token.start, f"{piece}! is refused in an .rt file")
        if token.kind != "text" and PROOF_SIGNS & set(piece):
            fail(text, token.start, f"proof sign {piece!r} would be left in the Rust")
        index += 1
    return changed(text, [(start, end, "") for start, end in spans] + instead)


LISTED = re.compile(r"[a-z][a-z0-9_]*(/[a-z][a-z0-9_]*)*\.r[ts]")


def listed_path(root, value, label):
    """A path of the list: in one way of writing only, inside of the repository, and with no link in it."""
    if not LISTED.fullmatch(value):
        raise ListError(f"{label} has to be a plain path from the top of the repository")
    path = root / value
    for step in [path, *path.parents][: value.count("/") + 1]:
        if step.is_symlink() or (step == path and path.exists() and (not path.is_file() or path.stat().st_nlink != 1)):
            raise ListError(f"{label} names a link, or something that is no file of its own")
    return path


def load_list(root):
    try:
        lines = (root / LIST).read_text(encoding="utf-8").splitlines()
    except (OSError, UnicodeError):
        raise ListError("the list cannot be read") from None
    rows = [line.split(" ") for line in lines if line and not line.startswith("#")]
    if not rows or any(len(row) != 2 for row in rows):
        raise ListError("every line has to be a file, one space and the place of what is made, and there has to be a line")
    entries = [Entry(*row, listed_path(root, row[0], "from"), listed_path(root, row[1], "to")) for row in rows]
    if len({entry.from_name for entry in entries}) != len(entries) or len({entry.to_name for entry in entries}) != len(entries):
        raise ListError("the same from or the same to is named twice")

    # tests/native.tests is the list of the proof. scripts/native_tests.py holds it against what the prover has really read.
    try:
        proof = (root / "tests" / "native.tests").read_text(encoding="utf-8")
    except (OSError, UnicodeError):
        raise ListError("tests/native.tests cannot be read") from None
    for entry in entries:
        if entry.from_name.endswith(".rt") and not re.search(rf"(?m)^{re.escape(entry.from_name)} has [1-9]\d* ensures, 0 requires,", proof):
            raise ListError("tests/native.tests does not say that from is proved")

    # A proved file may go to any place below decisions/src/, but not over what is written by hand.
    # A .rs file is never proved, so only the tests that stand beside a proved lib.rt may be in the list.
    proved = {entry.from_name: entry.to_name for entry in entries if entry.from_name.endswith(".rt")}
    tests = {f"{path.removesuffix('lib.rt')}tests.rs": f"{to.removesuffix('.rs')}/tests.rs"
             for path, to in proved.items() if path.endswith("/lib.rt")}  # fmt: skip
    for entry in entries:
        if entry.from_name.startswith("decisions/"):
            raise ListError("from names something that was made")
        if not re.fullmatch(r"decisions/src/.+\.rs", entry.to_name) or entry.to_name == "decisions/src/lib.rs":
            raise ListError("to has to be a .rs file below decisions/src/, and not lib.rs")
        if entry.from_name not in proved and tests.get(entry.from_name) != entry.to_name:
            raise ListError("from has to be an .rt file, or the tests.rs beside a lib.rt, which goes into the folder of its name")
    return entries


def render_all(entries):
    libraries = {entry.target.stem for entry in entries if entry.source.suffix == ".rt"}
    made = []
    for entry in entries:
        try:
            text = entry.source.read_bytes().decode("utf-8")
            body = text if entry.source.suffix == ".rs" else plain_rt(text, libraries)
        except Refused as error:
            print(f"{entry.from_name}:{error.line}: {error}")
            return None
        except UnicodeError:
            print(f"{entry.from_name}:1: the source is not UTF-8")
            return None
        except OSError:
            print(f"{entry.from_name}:1: the source cannot be read")
            return None
        result = HEADER.format(source=entry.from_name) + body
        made.append((entry, result.encode("utf-8")))
    return made


def make_command(entries):
    """Writes each file beside its place first, so a file that cannot be written changes nothing. Then it moves them one by
    one. When that is cut off in the middle, `check` is red, and another `make` repairs it."""
    made = render_all(entries)
    if made is None:
        return 1
    waiting = []
    try:
        for entry, content in made:
            entry.target.parent.mkdir(parents=True, exist_ok=True)
            handle, name = tempfile.mkstemp(dir=entry.target.parent, prefix=".made-")
            waiting.append((entry, name))
            with open(handle, "wb") as stream:
                stream.write(content)
            os.chmod(name, 0o644)
        while waiting:
            entry, name = waiting[0]
            os.replace(name, entry.target)
            waiting.pop(0)
    except OSError:
        for _, name in waiting:
            pathlib.Path(name).unlink(missing_ok=True)
        print(f"{entry.to_name}: cannot be written")
        return 1
    for entry, _ in made:
        print(f"{entry.to_name} from {entry.from_name}")
    return 0


def check_command(root, entries):
    made = render_all(entries)
    if made is None:
        return 1
    wrong = 0
    for entry, content in made:
        if not entry.target.is_file():
            print(f"{entry.to_name}: is missing")
            wrong += 1
        elif entry.target.read_bytes() != content:
            print(f"{entry.to_name}: is not what {entry.from_name} gives")
            wrong += 1

    expected = {entry.target.resolve() for entry in entries}
    source_root = root / "decisions" / "src"
    hand_lib = source_root / "lib.rs"
    if source_root.is_dir():
        for path in sorted(source_root.rglob("*.rs")):
            if path != hand_lib and path.resolve() not in expected:
                print(f"{path.relative_to(root).as_posix()}: nobody has named it")
                wrong += 1
    if wrong:
        return 1
    print(f"{len(entries)} files are what their decisions say")
    return 0


def test_prefix(root, entry):
    relative = entry.target.relative_to(root / "decisions" / "src")
    parts = list(relative.parts)
    parts[-1] = parts[-1][:-3]
    if parts[-1] in {"lib", "mod"}:
        parts.pop()
    return "::".join(parts) + "::" if parts else ""


def names_command(root, entries, file_name):
    try:
        native = (root / "tests" / "native.tests").read_text(encoding="utf-8")
        stable_text = pathlib.Path(file_name).read_text(encoding="utf-8")
    except (OSError, UnicodeError):
        print("names: a list of tests cannot be read")
        return 1

    proof = {entry.from_name: [] for entry in entries}
    for line in native.splitlines():
        parts = line.split()
        if len(parts) == 3 and parts[1] == "tests" and parts[0] in proof:
            proof[parts[0]].append(parts[2])

    expected = set()
    try:
        for entry in entries:
            prefix = test_prefix(root, entry)
            expected.update(prefix + name for name in proof[entry.from_name])
    except ValueError:
        print(f"{entry.to_name}: has no test path below decisions/src")
        return 1

    stable = set()
    for line in stable_text.splitlines():
        line = line.strip()
        if line.endswith(": test"):
            stable.add(line.removesuffix(": test"))

    wrong = 0
    for name in sorted(expected - stable):
        print(f"{name}: does not run with stable Rust")
        wrong += 1
    for name in sorted(stable - expected):
        print(f"{name}: is in no decision")
        wrong += 1
    if wrong:
        return 1
    print(f"{len(expected)} tests run with the proof and with stable Rust")
    return 0


def command_line(arguments):
    root = pathlib.Path(__file__).resolve().parent.parent
    rest = []
    index = 0
    seen_root = False
    while index < len(arguments):
        if arguments[index] == "--root":
            if seen_root or index + 1 >= len(arguments):
                raise ValueError
            root = pathlib.Path(arguments[index + 1]).resolve()
            seen_root = True
            index += 2
        else:
            rest.append(arguments[index])
            index += 1
    return root, rest


def main(arguments):
    try:
        root, rest = command_line(arguments)
    except ValueError:
        print("usage: plain_rust.py [--root FOLDER] make | check | names FILE")
        return 1
    if not rest or rest[0] not in {"make", "check", "names"}:
        print("usage: plain_rust.py [--root FOLDER] make | check | names FILE")
        return 1
    if rest[0] in {"make", "check"} and len(rest) != 1:
        return 1
    if rest[0] == "names" and len(rest) != 2:
        return 1
    try:
        entries = load_list(root)
    except ListError as error:
        print(f"{LIST}: {error}")
        return 1
    if rest[0] == "make":
        return make_command(entries)
    if rest[0] == "check":
        return check_command(root, entries)
    return names_command(root, entries, rest[1])


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
