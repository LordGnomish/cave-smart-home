"""deploy/loaded.py: what systemd and the kernel say is compared, and what changes by itself is nothing new."""
import json
import tempfile
import types
import unittest
from pathlib import Path
from unittest import mock

from deploy import loaded
from deploy import version
from security.run_program import ProgramError

UNITS = ("house.service", "hue-reader.service")
# It writes down how it was asked, says what stands in the file `NAME.says`, and ends with the number in `NAME.code`.
PLAYED = """#!/bin/sh
printf '%s\\n' "$@" > "$0.words"
cat "$0.says"
exit "$(cat "$0.code")"
"""
# What systemd writes behind each command: when it was started last, and how that has ended.
BEFORE = "ignore_errors=no ; start_time=[n/a] ; stop_time=[n/a] ; pid=0 ; code=(null) ; status=0/0 }"
SINCE = BEFORE.replace("start_time=[n/a]", "start_time=[Tue 2027-01-05 12:00:00 CET]").replace("pid=0", "pid=812")
HOUSE = f"""ExecStart={{ path=/opt/house/now/house ; argv[]=/opt/house/now/house run /etc/house/settings.json ; {SINCE}
Requires=system.slice house-settle.service sysinit.target
User=house
ReadWritePaths=/var/lib/house /run/house
NeedDaemonReload=no
Id=house.service
DropInPaths=
FragmentPath=/etc/systemd/system/house.service
"""
READER = f"""Id=hue-reader.service
ExecCondition={{ path=/usr/bin/python3 ; argv[]=/usr/bin/python3 wanted ; {BEFORE}
ExecStart={{ path=/a ; argv[]=/a one ; {BEFORE}
ExecStart={{ path=/b ; argv[]=/b two ; {BEFORE}
IPAddressAllow=192.0.2.7/32 127.0.0.0/8
NeedDaemonReload=no
"""
RULES = """# Warning: a line that belongs to no table
table inet house {
\tchain output {
\t\ttype filter hook output priority filter; policy accept;
\t\toif "lo" tcp dport 8080 reject with tcp reset
\t}
}
table ip other {
}
"""
SYSTEMCTL = HOUSE + "\n" + READER
ONE, TWO = [f"{line}\n" for line in READER.splitlines() if line.startswith("ExecStart=")]


class Loaded(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory(prefix="loaded-test-")
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)
        self.play("systemctl", SYSTEMCTL)
        self.play("nft", RULES)
        self.was = json.loads(json.dumps(self.read()))

    def play(self, name, says, code=0):
        for path, text in ((name, PLAYED), (f"{name}.says", says), (f"{name}.code", str(code))):
            (self.root / path).write_text(text)
        (self.root / name).chmod(0o755)

    def read(self):
        return loaded.read_loaded(self.root / "systemctl", self.root / "nft", list(UNITS))

    def differs(self, *sentences):
        self.assertEqual(list(loaded.differences(self.was, self.read())), list(sentences))

    def refused(self, name):
        with self.assertRaises(version.Wrong) as caught:
            self.read()
        self.assertEqual(str(caught.exception), f"{name} does not say what is loaded")

    def test_how_both_are_asked(self):
        show, words, *units = (self.root / "systemctl.words").read_text().splitlines()
        self.assertEqual((show, tuple(units)), ("show", UNITS))
        names = words.removeprefix("--property=").split(",")
        self.assertEqual(len(names), len(set(names)))
        wanted = {
            "Id", "FragmentPath", "DropInPaths", "NeedDaemonReload", "User", "ExecStart", "ReadWritePaths",
            "CapabilityBoundingSet", "SystemCallFilter", "IPAddressAllow",
        }
        self.assertLessEqual(wanted, set(names))
        self.assertTrue(set(names).isdisjoint({"MainPID", "ActiveState", "StateChangeTimestamp"}))
        self.assertEqual((self.root / "nft.words").read_text().splitlines(), ["--stateless", "list", "ruleset"])

    def test_it_has_a_minute(self):
        done = types.SimpleNamespace(stdout=SYSTEMCTL)
        with mock.patch.object(loaded, "run_program", return_value=done) as asked:
            self.read()
        for call in asked.call_args_list:
            self.assertEqual(call.kwargs, {"timeout": 60, "text": True, "capture_output": True, "check": True})

    def test_what_changes_by_itself(self):
        later = ("ignore_errors=no ; start_time=[Thu 2027-01-07 10:00:00 CET] ; stop_time=[Thu 2027-01-07 10:01:00 CET]"
                 " ; pid=9 ; code=exited ; status=1/0 }")
        says = HOUSE + "\n" + READER.replace(ONE + TWO, "") + ONE + TWO
        for old in (SINCE, BEFORE):
            says = says.replace(old, later)
        says = says.replace("system.slice house-settle.service", "house-settle.service system.slice")
        says = says.replace("192.0.2.7/32 127.0.0.0/8", "127.0.0.0/8 192.0.2.7/32")
        house, reader = says.split("\n\n")
        house = "\n".join(reversed(house.splitlines()))
        self.play("systemctl", f"{reader}\n{house}\n")
        self.play("nft", RULES.replace("# Warning: a line", "# Warning: another line").replace("\t", "    "))
        self.differs()

    def test_one_change_of_each_kind(self):
        house, reader = UNITS
        run = "run /etc/house/settings.json"
        cases = [
            ("User=house", "User=root", "User", house), ("/run/house\n", "/run/house /etc\n", "ReadWritePaths", house),
            ("DropInPaths=\n", "DropInPaths=/etc/systemd/system/house.service.d/more.conf\n", "DropInPaths", house),
            ("FragmentPath=/etc", "FragmentPath=/run", "FragmentPath", house),
            (run, "run /tmp/settings.json", "ExecStart", house),
            (run, "/etc/house/settings.json run", "ExecStart", house),
            (run, f"{run} ; ignore_errors=no ; start_time= more", "ExecStart", house),
            ("/a one", "/a other", "ExecStart", reader), (ONE + TWO, TWO + ONE, "ExecStart", reader),
            (TWO, "", "ExecStart", reader), ("python3 wanted", "python3 true", "ExecCondition", reader),
            ("192.0.2.7/32", "192.0.2.8/32", "IPAddressAllow", reader),
            (" house-settle.service", "", "Requires", house), ("User=house\n", "", "User", house),
            ("Id=house.service\n", "Id=house.service\nTasksMax=9\n", "TasksMax", house),
        ]
        for old, new, name, unit in cases:
            with self.subTest(old=old, new=new):
                self.assertEqual(SYSTEMCTL.count(old), 1)
                self.play("systemctl", SYSTEMCTL.replace(old, new))
                self.differs(f"systemd has loaded another {name} for {unit}")

    def test_another_file_is_there_now(self):
        self.play("systemctl", HOUSE.replace("Reload=no", "Reload=yes") + "\n" + READER)
        self.differs("systemd would load something else for house.service now")

    def test_the_rules(self):
        cases = [
            (RULES.replace("dport 8080", "dport 8081"), ["the kernel has other rules in the table inet house"]),
            (RULES.replace("table ip other {\n}\n", ""), ["the kernel has lost the table ip other"]),
            (RULES + "table ip6 more {\n}\n", ["the kernel has a new table ip6 more"]),
            ("", ["the kernel has lost the table inet house", "the kernel has lost the table ip other"]),
        ]
        for says, sentences in cases:
            with self.subTest(sentences=sentences):
                self.play("nft", says)
                self.differs(*sentences)

    def test_all_sentences_in_their_order(self):
        says = SYSTEMCTL.replace("User=house", "User=root").replace("/run/house\n", "/run/other\n")
        self.play("systemctl", says.replace("Reload=no", "Reload=yes").replace("/a one", "/a other"))
        self.play("nft", RULES.replace("table ip other", "table arp other").replace("8080", "8081"))
        self.differs(
            "systemd has loaded another ReadWritePaths for house.service",
            "systemd has loaded another User for house.service",
            "systemd would load something else for house.service now",
            "systemd has loaded another ExecStart for hue-reader.service",
            "systemd would load something else for hue-reader.service now",
            "the kernel has a new table arp other", "the kernel has other rules in the table inet house",
            "the kernel has lost the table ip other")

    def test_no_answer(self):
        cases = {
            "an empty answer": "", "one of two units": HOUSE, "one unit more": f"{SYSTEMCTL}\nId=more.service\n",
            "a unit twice": f"{SYSTEMCTL}\n{HOUSE}", "a block without Id": SYSTEMCTL.replace("Id=house.service\n", ""),
            "a line break in an argument": SYSTEMCTL.replace("/a one", "/a one\nNobody=has asked for this"),
        }
        for case, says in cases.items():
            with self.subTest(case):
                self.play("systemctl", says)
                self.refused("systemctl")
        self.play("systemctl", SYSTEMCTL, 1)
        self.refused("systemctl")
        self.play("systemctl", SYSTEMCTL)
        self.play("nft", RULES, 1)
        self.refused("nft")
        (self.root / "nft.code").write_text("0")
        (self.root / "nft.says").write_bytes(b"\xff")
        self.refused("nft")
        for error in (OSError("gone"), ProgramError("late")):
            with self.subTest(error=error), mock.patch.object(loaded, "run_program", side_effect=error):
                self.refused("systemctl")
