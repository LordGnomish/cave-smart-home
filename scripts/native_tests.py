"""Proves all crates of this repository, runs their tests, and compares what it finds with tests/native.tests.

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
# What a crate with a complete proof says of itself. Shims are for foreign code, which the prover can only believe.
COMPLETE = {"proved": True, "proves_on_build": True, "unproved": None, "axioms": None, "shims": None}
# A line of the list with a planted mistake: the file, the wrong text, the right one, and the contract with its function.
MISTAKE = r'(\S+) refuses "(.*)" for "(.+)" because of (\w+ in \w+)'


def red_if(wrong, reason):
    """Ends everything if something is wrong, and shows it if it is a list of lines."""
    if wrong:
        raise SystemExit("\n    ".join([f"red: {reason}", *(wrong if type(wrong) is list else [])]))


def checksum(file):
    return hashlib.sha256(file.read_bytes()).hexdigest()


def read(file):
    return (ROOT / file).read_text(encoding="utf-8")


def unpack(release):
    red_if(checksum(release) != RELEASE, "this is another release of the compiler")
    with tarfile.open(release) as files:
        content = files.extractfile("rattle-0.2.0-linux-x86_64/rattle/build/rattle").read()
    COMPILER.parent.mkdir(exist_ok=True)
    COMPILER.write_bytes(content)
    COMPILER.chmod(0o700)


def check_tools(bazel):
    git = [shutil.which("git"), "-C", str(RATTLE)]
    commit, changes = (run_program([*git, *words], check=True, capture_output=True, text=True, timeout=60).stdout
                       for words in (["rev-parse", "HEAD"], ["status", "--porcelain"]))
    here = {
        "Rattle": (commit + changes).strip(),
        "compiler": checksum(COMPILER),
        "Bazel": checksum(bazel),
        "MODULE.bazel": checksum(ROOT / "MODULE.bazel"),
        "MODULE.bazel.lock": checksum(ROOT / "MODULE.bazel.lock"),
    }
    red_if([f"another {name}: {here[name]}" for name in RIGHT if here[name] != RIGHT[name]], "nothing starts")


def start(bazel, way, *words, folder=None, **options):
    done = run_program([*bazel, way, "--lockfile_mode=error", *words], cwd=str(folder or ROOT), timeout=4 * 3600, **options)
    red_if(done.returncode, f"bazel {way} failed, so a proof, a test or a BUILD file is wrong\n{done.stderr or ''}")
    return done.stdout


def ask_for_rules(bazel):
    """Everything that the BUILD files declare, also what is tagged manual: each label with its facts."""
    rules = {}
    for line in start(bazel, "query", "--output=streamed_jsonproto", "//...", capture_output=True, text=True).splitlines():
        rule = json.loads(line)["rule"]
        facts = {it["name"]: it.get("stringListValue", it.get("booleanValue", it.get("stringValue"))) for it in rule["attribute"]}
        rules[rule["name"]] = {**facts, "kind": rule["ruleClass"]}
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


def contracts_in(text):
    """Each contract with its function. Nobody can name one that has no name, so that is always red."""
    contracts, function = [], ""
    for new_function, name in re.findall(r"\bfn\s+(\w+)|\bensures\b\s*(\w*)", text):
        if new_function:
            function = new_function
        else:
            contracts.append(f"{name or 'a contract without a name'} in {function}")
    return contracts


def lines_of_the_sources(rules):
    proved = {file for rule in rules.values() for file in sources(rule)}
    lines = []
    for file in sorted(proved | {str(file.relative_to(ROOT)) for file in ROOT.glob("**/*.rt")}):
        text = re.sub(r"//.*|/\*(?s:.*?)\*/", "", read(file))
        numbers = ", ".join(f"{text.split().count(word)} {word}" for word in ("ensures", "requires", "#[total]"))
        # A file that no crate reads may look as if it was proved. So the list has to say that it is not.
        lines.append(f"{file} has {numbers}" if file in proved else f"{file} is not proved")
        lines += [f"{file} tests {name}" for name in tests_in(text)]
        lines += [f"{file} needs a mistake because of {it}" for it in contracts_in(text) if file in proved]
    return lines


def names_that_ran(rules):
    logs = [read(f"bazel-testlogs/{path(label)}/test.log") for label, rule in rules.items() if rule["kind"].endswith("_test")]
    return [name for log in logs for name in re.findall(r"^ok +\S+::(\w+)$", log, re.M)]


def compare(listed, found, where):
    """Both have to be the same, name by name. An equal number is not enough."""
    wrong = [f"only in tests/native.tests: {it}" for it in (Counter(listed) - Counter(found)).elements()]
    wrong += [f"only in {where}: {it}" for it in (Counter(found) - Counter(listed)).elements()]
    red_if(wrong, f"tests/native.tests and {where} are not the same")


def look(program):
    """Whether the prover ends without an error, what it leaves open (the file, and the contract with its function), and all other errors."""
    done = run_program([program], capture_output=True, text=True, timeout=1800)
    goals, errors, file, function = [], [], "", ""
    for line in (done.stdout + done.stderr).splitlines():
        if line.startswith(("error", "warning")):
            file, function = "", ""  # What stands below belongs to this one, and to nothing above.
        if found := re.match(r"error: `(?:\S+-)?(\w+)` has goals ", line):
            function = found[1]
        elif line.startswith("error"):
            errors.append(line)
        elif found := re.match(r" +--> (.+):\d+:\d+$", line):
            file = found[1]
        # The goal of a contract starts with "returns". Any other goal keeps its whole name.
        elif found := re.match(r" +goal (?:returns\S*-clause-)?([^\s,]+)(?:, line \d+)? : ", line):
            goals.append((file, f"{found[1]} in {function}"))
    return done.returncode == 0, goals, errors


def plant(bazel, rules, mistakes):
    """Plants one mistake after the other in a copy of the repository. The prover has to refuse each of them."""
    with tempfile.TemporaryDirectory() as folder:
        copy, program, ready = Path(folder, "copy"), str(Path(folder, "look")), None
        Path(folder, "rattle").symlink_to(RATTLE)
        for mistake in mistakes:
            file, wrong, right, contract = mistake.groups()
            if file != ready:
                shutil.copytree(ROOT, copy, ignore=shutil.ignore_patterns(".git", "bazel-*"), dirs_exist_ok=True)
                # Bazel writes a program that has the prover look at one crate. That takes seconds, a proof takes minutes.
                crate = next(label for label, rule in rules.items() if rule["kind"] == "_dev" and file in sources(rule))
                start(bazel, "run", f"--script_path={program}", crate, folder=copy, capture_output=True, text=True)
                red_if(look(program) != (True, [], []), f"the prover refuses {file} before a mistake is planted")
                ready = file
            (copy / file).write_text(read(file).replace(right, wrong), encoding="utf-8")
            fine, goals, errors = look(program)
            red_if(errors, f"this mistake does not even compile, so it says nothing about the contract\n    {mistake[0]}")
            red_if(fine or (file, contract) not in goals,
                   f"the prover does not refuse this mistake because of this contract\n    {mistake[0]}")
            others = sorted({goal for _, goal in goals} - {contract})
            print(f"{mistake[0]}. Also open: {', '.join(others) or 'nothing'}", flush=True)


def prove(program, folder):
    check_tools(program)
    bazel = [str(program), "--batch", "--ignore_all_rc_files", f"--output_base={folder}"]
    rules = ask_for_rules(bazel)
    # A crate has to say each of these facts itself. One that is missing is as red as a wrong one.
    incomplete = [label for label, rule in rules.items()
                  if any(rule.get(fact, "missing" if "root" in rule else it) != it for fact, it in COMPLETE.items())]
    red_if(incomplete, "the proof of these would not be complete")

    lines = [line for line in read("tests/native.tests").splitlines() if line and not line.startswith("#")]
    mistakes = [it for it in (re.fullmatch(MISTAKE, line) for line in lines) if it]
    listed = [line for line in lines if not re.fullmatch(MISTAKE, line)]
    names = [line.split()[-1] for line in listed if " tests " in line]
    listed += sorted({f"{it[1]} needs a mistake because of {it[4]}" for it in mistakes})
    compare(listed, lines_of_the_sources(rules), "the sources")
    red_if([it[0] for it in mistakes if read(it[1]).count(it[3]) != 1], "the text that a mistake replaces stands exactly once in its file")
    red_if([name for name in names if names.count(name) > 1], "the name of a test stands only once in the whole repository")

    # One step at a time: a proof of Rattle's own library needs most of the memory of a machine.
    start(bazel, "test", "--jobs=1", "--keep_going", "--nocache_test_results", "--test_output=errors",
          *(label for label, rule in rules.items() if rule["kind"] != "_dev"))
    compare(names, names_that_ran(rules), "the run")
    plant(bazel, rules, mistakes)
    print(f"green: all crates are proved, {len(names)} tests ran, and the prover refused {len(mistakes)} planted mistakes")


if __name__ == "__main__":
    way, files = sys.argv[1:2], [Path(word).absolute() for word in sys.argv[2:]]
    if way == ["unpack"] and len(files) == 1:
        unpack(*files)
    elif way == ["prove"] and len(files) == 2:
        prove(*files)
    else:
        raise SystemExit(__doc__)
