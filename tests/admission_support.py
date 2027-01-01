"""Shared test-only admission helpers. No production adapter behavior."""
import os
from pathlib import Path
import sys
import tempfile
import threading
import unittest


def assert_fifo_rejected(test, loader, expected_message, adapter):
    """Assert a loader rejects a FIFO promptly with its established error."""
    with tempfile.TemporaryDirectory() as tmp:
        fifo = Path(tmp) / "snapshot.fifo"
        os.mkfifo(fifo)
        outcome = []

        def call():
            try:
                loader(fifo)
            except ValueError as error:
                outcome.append(error)

        thread = threading.Thread(target=call, daemon=True)
        thread.start()
        thread.join(5)
        test.assertFalse(thread.is_alive(), f"{adapter} admission blocked on FIFO")
    test.assertEqual(len(outcome), 1)
    test.assertEqual(str(outcome[0]), expected_message)


# The folders whose tests the workflow "Research reference tests" runs, and the list that names every one of them.
INVENTORY = Path(__file__).resolve().with_name("reference.tests")
INVENTORY_FOLDERS = ("tests", "house/check")


def _walk(suite):
    for item in suite:
        if isinstance(item, unittest.TestSuite):
            yield from _walk(item)
        else:
            yield item


def found_tests(root, folders=INVENTORY_FOLDERS):
    """'<folder> <name>' for every test that unittest finds in these folders, and what could not be loaded."""
    found, broken = [], []
    # The tests import the modules at the top of the repository, also when this file runs as a program from tests/.
    root = str(Path(root).resolve())
    if root not in sys.path:
        sys.path.insert(0, root)
    for folder in folders:
        # Each folder is the top of its own tests. Without this, Python 3.10 cannot load house/check.
        start = str(Path(root) / folder)
        suite = unittest.defaultTestLoader.discover(start, pattern="test_*.py", top_level_dir=start)
        for test in _walk(suite):
            name = test.id()
            if type(test).__name__ == "_FailedTest":
                broken.append(f"{folder} {name}")
            else:
                found.append(f"{folder} {name}")
    return found, broken


def listed_tests(listing=INVENTORY):
    """The lines of the list, without comments and empty lines. The list has to be sorted and without a line twice."""
    lines = [line for line in Path(listing).read_text(encoding="utf-8").splitlines() if line and not line.startswith("#")]
    problems = []
    if not lines:
        problems.append(f"{Path(listing).name} names no test")
    twice = sorted({line for line in lines if lines.count(line) > 1})
    problems += [f"named twice: {line}" for line in twice]
    if lines != sorted(lines):
        problems.append(f"{Path(listing).name} is not sorted")
    return lines, problems


def inventory_problems(root, listing=INVENTORY, folders=INVENTORY_FOLDERS):
    """What differs between the list and the tests that unittest finds. Nothing differs when the result is empty."""
    listed, problems = listed_tests(listing)
    found, broken = found_tests(root, folders)
    problems += [f"cannot be loaded: {name}" for name in sorted(broken)]
    problems += [f"only in the list: {name}" for name in sorted(set(listed) - set(found))]
    problems += [f"not in the list: {name}" for name in sorted(set(found) - set(listed))]
    problems += [f"found twice: {name}" for name in sorted({name for name in found if found.count(name) > 1})]
    return problems, len(found)


def main(argv):
    """python3 tests/admission_support.py [ROOT [LIST]]: 0 when the list and the tests are the same, else 1."""
    root = Path(argv[1]) if len(argv) > 1 else Path(__file__).resolve().parents[1]
    listing = Path(argv[2]) if len(argv) > 2 else INVENTORY
    if len(argv) > 3:
        print("usage: admission_support.py [ROOT [LIST]]", file=sys.stderr)
        return 1
    try:
        problems, found = inventory_problems(root, listing)
    except Exception as exc:  # a list or folder that cannot be read is red, not green
        print(f"the list of the tests cannot be checked: {type(exc).__name__}", file=sys.stderr)
        return 1
    if problems or found == 0:
        for problem in problems or ["unittest finds no test"]:
            print(problem, file=sys.stderr)
        return 1
    print(f"{found} tests, and each is in tests/reference.tests")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
