"""Proves all Rattle code of this repository, runs its tests, and compares them with tests/native.tests.

    python3 scripts/native_tests.py unpack RELEASE       takes the compiler out of the release that was fetched
    python3 scripts/native_tests.py prove BAZEL FOLDER   does everything else. Bazel keeps its work in FOLDER

docs/native-proof.md says what has to lie where, and what green means.
"""
from collections import Counter
import hashlib
import json
from pathlib import Path
import re
import shutil
import sys
import tarfile
import tempfile

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT))
from security.run_program import run_program

RATTLE = ROOT.parent / "rattle"
COMPILER = RATTLE / "rattle/build/rattle"
RELEASE = "a6bd5c569f2d0d807fcdf1638fa00a08abf07a3fa051013fc587f759c2a55da7"
# Nothing starts with anything else. MODULE.bazel says where Rattle lies. Its lock file says what Bazel fetches, and
# Bazel itself does not notice every change in it.
RIGHT = {
    "Rattle": "3237c1496bb7566637d2bacf51c67d8c984d4e56",
    "compiler": "f33002fbf311d44a0c1d4df229dbcbed5bdb06e401a992fb12f615fdc35747e0",
    "Bazel": "7f775b54bbec487efaf0f49ccda1d2ed02cd34f582edfdd6aeeec76e39ef585c",
    "MODULE.bazel": "16400942e2fbd61b578720c439411ab0831232900e0df5d0620d7c6d55aabbc6",
    "MODULE.bazel.lock": "d27c0baad0207070a6e24a86d7eca7ea514d02cc7938c37bd2981ca037b10665",
}
LOCKED = "--lockfile_mode=error"
# What Bazel says of a crate with a complete proof. Shims are for foreign code, which the prover can only believe.
COMPLETE = {"proved": True, "proves_on_build": True, "unproved": None, "axioms": None, "shims": None}


def red(reason, lines=()):
    raise SystemExit("\n    ".join([f"red: {reason}", *lines]))


def checksum(file):
    return hashlib.sha256(file.read_bytes()).hexdigest()


def read(file):
    return (ROOT / file).read_text(encoding="utf-8")


def unpack(release):
    if checksum(release) != RELEASE:
        red("this is another release of the compiler")
    with tarfile.open(release) as files:
        content = files.extractfile("rattle-0.2.0-linux-x86_64/rattle/build/rattle").read()
    COMPILER.parent.mkdir(exist_ok=True)
    COMPILER.write_bytes(content)
    COMPILER.chmod(0o700)


def answer(command, folder):
    """What a program says. It is red if the program fails."""
    done = run_program(command, cwd=str(folder), capture_output=True, text=True, timeout=1800)
    if done.returncode:
        red(f"{' '.join(command)} failed", done.stderr.splitlines())
    return done.stdout


def check_tools(bazel):
    git = shutil.which("git")
    here = {
        # The commit, and each file that somebody has changed since.
        "Rattle": (answer([git, "rev-parse", "HEAD"], RATTLE) + answer([git, "status", "--porcelain"], RATTLE)).strip(),
        "compiler": checksum(COMPILER),
        "Bazel": checksum(bazel),
        "MODULE.bazel": checksum(ROOT / "MODULE.bazel"),
        "MODULE.bazel.lock": checksum(ROOT / "MODULE.bazel.lock"),
    }
    others = [f"another {name}: {here[name]}" for name in RIGHT if here[name] != RIGHT[name]]
    if others:
        red("nothing starts", others)


def ask_for_rules(bazel):
    """Everything that the BUILD files declare, also what is tagged manual: each label with its facts."""
    rules = {}
    for line in answer([*bazel, "query", LOCKED, "--output=streamed_jsonproto", "//..."], ROOT).splitlines():
        rule = json.loads(line)["rule"]
        rules[rule["name"]] = {"kind": rule["ruleClass"]}
        for fact in rule["attribute"]:
            value = fact.get("stringListValue", fact.get("booleanValue", fact.get("stringValue")))
            rules[rule["name"]][fact["name"]] = value
    return rules


def path(label):
    return label.replace(":", "/").strip("/")


def sources(rule):
    """The files of this repository that a crate is made of. Only a crate has a root."""
    return [path(label) for label in rule.get("srcs") or [] if "root" in rule and label.startswith("//")]


def tests_in(text):
    """The functions after #[test]. If a macro makes them, each name stands alone in a line, with a colon behind it."""
    names = re.findall(r"#\[test\][^{;]*?\bfn (\$?\w+)", text)
    if any(name.startswith("$") for name in names):
        names += re.findall(r"^\s*(\w+):[ \t]*$", text, re.M)
    return [name for name in names if not name.startswith("$")]


def lines_of_the_sources(rules):
    proved = {file for rule in rules.values() for file in sources(rule)}
    # The tests of a file that no crate reads would never run. So they are looked for too.
    unread = {str(file.relative_to(ROOT)) for file in ROOT.glob("**/*.rt")} - proved
    lines = []
    for file in sorted(proved | unread):
        text = re.sub(r"//.*|/\*(?s:.*?)\*/", "", read(file))
        if file in proved:
            numbers = [f"{text.split().count(word)} {word}" for word in ("ensures", "requires", "#[total]")]
            lines.append(f"{file} has {', '.join(numbers)}")
        lines += [f"{file} tests {name}" for name in tests_in(text)]
    return lines


def names_that_ran(rules):
    logs = [read(f"bazel-testlogs/{path(label)}/test.log") for label, rule in rules.items() if rule["kind"].endswith("_test")]
    return [name for log in logs for name in re.findall(r"^ok +\S+::(\w+)$", log, re.M)]


def compare(listed, found, where):
    """Both have to be the same, name by name. An equal number is not enough."""
    wrong = [f"only in tests/native.tests: {it}" for it in (Counter(listed) - Counter(found)).elements()]
    wrong += [f"only in {where}: {it}" for it in (Counter(found) - Counter(listed)).elements()]
    if wrong:
        red(f"tests/native.tests and {where} are not the same", wrong)


def plant(bazel, rules, mistakes):
    """Plants one mistake after the other in a copy of the repository. The prover has to refuse each of them."""
    with tempfile.TemporaryDirectory() as folder:
        copy, look, crate = Path(folder, "copy"), str(Path(folder, "look")), None
        shutil.copytree(ROOT, copy, ignore=shutil.ignore_patterns(".git", "bazel-*"))
        Path(folder, "rattle").symlink_to(RATTLE)
        for line in mistakes:
            file, wrong, right, contract = re.fullmatch(r'(\S+) refuses "(.*)" for "(.+)" because of (\w+)', line).groups()
            if crate is None or file not in sources(rules[crate]):
                # Bazel writes a program that has the prover look at one crate. That takes seconds, not hours.
                crate = next(label for label, rule in rules.items() if rule["kind"] == "_dev" and file in sources(rule))
                answer([*bazel, "run", LOCKED, f"--script_path={look}", crate], copy)
            (copy / file).write_text(read(file).replace(right, wrong), encoding="utf-8")
            done = run_program([look], capture_output=True, text=True, timeout=1800)
            (copy / file).write_text(read(file), encoding="utf-8")
            if f"-clause-{contract}," not in done.stdout + done.stderr:
                red("the prover does not refuse this mistake because of this contract", [line])


def prove(bazel, folder):
    check_tools(bazel)
    bazel = [str(bazel), "--batch", "--ignore_all_rc_files", f"--output_base={folder}"]
    rules = ask_for_rules(bazel)
    incomplete = [label for label, rule in rules.items() if any(rule.get(fact, it) != it for fact, it in COMPLETE.items())]
    if incomplete:
        red("the proof of these would not be complete", incomplete)

    lines = [line for line in read("tests/native.tests").splitlines() if line and not line.startswith("#")]
    mistakes = [line for line in lines if " refuses " in line]
    listed = [line for line in lines if line not in mistakes]
    names = [line.split()[-1] for line in listed if " tests " in line]
    compare(listed, lines_of_the_sources(rules), "the sources")

    # One step at a time: a proof of Rattle's own library needs most of the memory of a machine.
    done = run_program([*bazel, "test", LOCKED, "--jobs=1", "--keep_going", "--nocache_test_results", "--test_output=errors",
                        *(label for label, rule in rules.items() if rule["kind"] != "_dev")], cwd=str(ROOT), timeout=5 * 3600)
    if done.returncode:
        red("a proof or a test failed. Bazel says above which one")
    compare(names, names_that_ran(rules), "the run")
    plant(bazel, rules, mistakes)
    print(f"green: everything is proved, {len(names)} tests ran, and the prover refused {len(mistakes)} planted mistakes")


if __name__ == "__main__":
    way, files = sys.argv[1:2], [Path(word).absolute() for word in sys.argv[2:]]
    if way == ["unpack"] and len(files) == 1:
        unpack(*files)
    elif way == ["prove"] and len(files) == 2:
        prove(*files)
    else:
        raise SystemExit(__doc__)
