"""deploy/make_version.py: which panel, which checks and which version count, asked of a GitHub that is played."""
import datetime
import json
from pathlib import Path

from deploy.version_trial import BEFORE
from deploy.version_trial import COMMIT
from deploy.version_trial import FILE
from deploy.version_trial import FIRST
from deploy.version_trial import OURS
from deploy.version_trial import PANEL
from deploy.version_trial import PROGRAMS
from deploy.version_trial import RELEASE
from deploy.version_trial import RUN
from deploy.version_trial import TREES
from deploy.version_trial import Played
from deploy.version_trial import a_job
from deploy.version_trial import a_release
from deploy.version_trial import a_run
from deploy.version_trial import rules
from deploy.version_trial import sha256


class MakesVersion(Played):
    def version_data(self):
        return json.loads((self.folder / "version.json").read_bytes())

    def test_all_is_right(self):
        _, said = self.good()
        raw = (self.folder / "version.json").read_bytes()
        data = json.loads(raw)
        keys = ("form", "epoch", "number", "together", "machine")
        self.assertEqual([data[k] for k in keys], [1, self.parts["epoch"], 57, RUN, self.parts["machine"]])
        made, until = (datetime.datetime.fromisoformat(data[k]) for k in ("made", "until"))
        self.assertLessEqual(made, datetime.datetime.now(datetime.timezone.utc))
        self.assertLess(datetime.datetime.now(datetime.timezone.utc) - made, datetime.timedelta(seconds=30))
        self.assertEqual(until - made, datetime.timedelta(days=30))
        root = Path(__file__).resolve().parents[1]
        flow = {"path": RELEASE, "commit": COMMIT, "sha256": sha256((root / RELEASE).read_bytes())}
        self.assertEqual(data["workflow"], flow)
        prog = {"repository": OURS, "commit": COMMIT, "tree": TREES[COMMIT], "sha256": sha256(PROGRAMS)}
        pane = {"repository": PANEL, "commit": BEFORE, "tree": TREES[BEFORE], "sha256": sha256(FILE)}
        self.assertEqual(data["parts"], {"programs": prog, "panel": pane})
        tested = {OURS: {"tree": TREES[COMMIT], "checks": {"build": 101, "gates": 111}},
                  PANEL: {"tree": TREES[BEFORE], "checks": {"gates": 211}}}
        self.assertEqual(data["tested"], tested)
        self.assertEqual((self.folder / "panel.tar.gz").read_bytes(), FILE)
        self.assertEqual(said.splitlines()[-1], f"Version 57, and the checksum of version.json is {sha256(raw)}")
        self.assertEqual(self.slept, 0)
        self.assertEqual(self.asked[0], ["api", f"repos/{OURS}/releases?per_page=100"])

    def test_which_panel_is_newest(self):
        releases = f"repos/{PANEL}/releases"
        newest = self.answers[f"repos/{PANEL}/commits"][0]["sha"]
        cases = (("another order", [a_release(FIRST, b"the first panel", 800)]),
                 ("a draft of the newest commit", [a_release(newest, draft=True, number=900)]),
                 ("a commit that is not on main", [a_release("e" * 40, number=901)]))
        for name, extra in cases:
            with self.subTest(name):
                self.answers[releases] = extra + [a_release(BEFORE)]
                self.good()
                self.assertEqual(self.version_data()["parts"]["panel"]["commit"], BEFORE)
        with self.subTest("without the release of BEFORE it is FIRST"):
            self.answers[releases] = [a_release(FIRST, b"the first panel", 800)]
            self.answers[f"repos/{PANEL}/actions/runs"] = [a_run(21, "gates", FIRST)]
            self.good()
            self.assertEqual(self.version_data()["parts"]["panel"]["commit"], FIRST)

    def test_long_lists_come_in_pages(self):
        runs = f"repos/{OURS}/actions/runs"
        self.answers[runs] = [a_run(i, "nightly", COMMIT, event="schedule") for i in range(1, 150)]
        self.answers[runs] += [a_run(RUN, "release", COMMIT), a_run(11, "gates", COMMIT)]
        self.answers[f"{runs}/149/jobs"] = [a_job(149000, "nightly")]
        self.answers[f"{runs}/{RUN}/jobs"] = [a_job(1000 + i, f"other{i}") for i in range(130)]
        self.answers[f"{runs}/{RUN}/jobs"] += [a_job(102, "version", None), a_job(101, "build")]
        deletions = [{"type": "deletion"} for _ in range(100)]
        self.answers[f"repos/{OURS}/rules/branches/main"] = deletions + rules("build", "gates")
        self.good()
        self.assertEqual(self.version_data()["tested"][OURS]["checks"], {"build": 101, "gates": 111})
        self.assertTrue(any("actions/runs?" in q[-1] and "page=2" in q[-1] for q in self.asked))
        self.assertTrue(any("/jobs?" in q[-1] and "page=2" in q[-1] for q in self.asked))
        self.assertTrue(any("rules/branches/main?" in q[-1] and "page=2" in q[-1] for q in self.asked))

    def test_only_what_main_has_looked_at_counts(self):
        runs = f"repos/{OURS}/actions/runs"
        base = [a_run(RUN, "release", COMMIT), a_run(11, "gates", COMMIT)]
        self.answers[f"{runs}/900/jobs"] = [a_job(901, "gates", "failure")]
        cases = ({"event": "pull_request"}, {"event": "pull_request_target"},
                 {"head_branch": "dev"}, {"head_sha": "d" * 40})
        for words in cases:
            with self.subTest(words):
                self.answers[runs] = [a_run(900, "gates", COMMIT, **words)] + base
                self.good()
                self.assertEqual(self.version_data()["tested"][OURS]["checks"], {"build": 101, "gates": 111})

    def test_the_newest_run_of_each_workflow_counts(self):
        runs = f"repos/{OURS}/actions/runs"
        base = [a_run(RUN, "release", COMMIT), a_run(11, "gates", COMMIT)]
        for event in ("push", "schedule", "workflow_dispatch"):
            with self.subTest("red after green", event=event):
                self.answers[runs] = [a_run(11, "gates", COMMIT), a_run(900, "gates", COMMIT, event=event)] + base
                self.answers[f"{runs}/900/jobs"] = [a_job(901, "gates", "failure")]
                self.refused(f"the check gates of {OURS} is not green")
        with self.subTest("a red job of another workflow with the same name"):
            self.answers[runs] = base + [a_run(800, "nightly", COMMIT, event="schedule")]
            self.answers[f"{runs}/800/jobs"] = [a_job(801, "gates", "failure")]
            self.refused(f"the check gates of {OURS} is not green")
        with self.subTest("green after red, the green one first in the list"):
            self.answers[runs] = [a_run(12, "gates", COMMIT)] + base
            self.answers[f"{runs}/12/jobs"] = [a_job(121, "gates")]
            self.answers[f"{runs}/11/jobs"] = [a_job(111, "gates", "failure")]
            self.good()
            self.assertEqual(self.version_data()["tested"][OURS]["checks"]["gates"], 121)
        with self.subTest("two jobs with one name"):
            self.answers[runs] = base
            self.answers[f"{runs}/11/jobs"] = [a_job(111, "gates", "failure"), a_job(113, "gates")]
            self.refused(f"the check gates of {OURS} is not green")
            self.answers[f"{runs}/11/jobs"] = [a_job(111, "gates"), a_job(113, "gates")]
            self.good()
            self.assertEqual(self.version_data()["tested"][OURS]["checks"]["gates"], 113)

    def test_it_waits(self):
        """For a check that is not there yet, then runs for two rounds, and then is green."""
        jobs = f"repos/{OURS}/actions/runs/11/jobs"
        builds = f"repos/{OURS}/actions/runs/{RUN}/jobs"
        self.answers[jobs] = [a_job(112, "size")]
        self.answers[builds] = []
        rounds = [[a_job(111, "gates", None)], [a_job(111, "gates", None)], [a_job(111, "gates")]]

        def later():
            if rounds:
                self.answers[jobs] = rounds.pop(0)
                self.answers[builds] = [a_job(101, "build")]

        self.later = later
        _, said = self.good()
        self.assertEqual(self.slept, 360)
        lines = [line for line in said.splitlines() if line.startswith("Waiting for ")]
        self.assertEqual(lines, [f"Waiting for build, gates of {OURS}"] + [f"Waiting for gates of {OURS}"] * 2)

    def test_it_does_not_wait_for_ever(self):
        panel_jobs = f"repos/{PANEL}/actions/runs/21/jobs"
        our_jobs = f"repos/{OURS}/actions/runs/11/jobs"
        self.later = lambda: None
        with self.subTest("the panel comes after 40 minutes, one of ours never"):
            self.slept = 0
            self.answers[panel_jobs] = []
            self.answers[our_jobs] = [a_job(112, "size")]
            self.later = lambda: self.slept >= 2400 and self.answers.update({panel_jobs: [a_job(211, "gates")]})
            self.refused(f"the check gates has not looked at {OURS}")
            self.assertTrue(3600 <= self.slept <= 3720, self.slept)
        self.later = lambda: None
        with self.subTest("the panel runs for ever"):
            self.slept = 0
            self.answers[panel_jobs] = [a_job(211, "gates", None)]
            self.refused(f"the check gates has not looked at {PANEL}")
            self.assertTrue(3600 <= self.slept <= 3720, self.slept)
        with self.subTest("the hour begins with the program, and each question before the checks takes 100 seconds"):
            self.slept, gh = 0, self.gh

            def slow(command, **options):
                self.slept += 0 if "rules" in command[-1] or "actions" in command[-1] else 100
                return gh(command, **options)

            self.gh = slow
            self.refused(f"the check gates has not looked at {PANEL}")
            self.assertTrue(3600 <= self.slept <= 3720, self.slept)

    def test_a_check_that_is_not_green(self):
        our_jobs = f"repos/{OURS}/actions/runs/11/jobs"
        panel_jobs = f"repos/{PANEL}/actions/runs/21/jobs"
        for end in ("failure", "cancelled", "skipped", "neutral", "timed_out"):
            for ours in (True, False):
                with self.subTest(ours=ours, end=end):
                    self.slept = 0
                    self.answers[our_jobs] = [a_job(111, "gates", end if ours else None)]
                    self.answers[panel_jobs] = [a_job(211, "gates")] if ours else [a_job(211, "gates", end)]
                    self.refused(f"the check gates of {OURS if ours else PANEL} is not green")
                    self.assertEqual(self.slept, 0)

    def test_what_main_asks_for(self):
        our_rules = f"repos/{OURS}/rules/branches/main"
        panel_rules = f"repos/{PANEL}/rules/branches/main"
        no_id = [{"type": "required_status_checks", "parameters": {"required_status_checks": [{"context": "build"}]}}]
        cases = [
            (our_rules, [], f"main of {OURS} asks for no check"),
            (our_rules, rules(), f"main of {OURS} asks for no check"),
            (our_rules, no_id, f"the check build of {OURS} can come from anywhere"),
            (our_rules, rules("build", app=1), f"the check build of {OURS} can come from anywhere"),
            (panel_rules, rules("gates", app=99), f"the check gates of {PANEL} can come from anywhere"),
            (panel_rules, rules(), f"main of {PANEL} asks for no check"),
        ]
        for address, answer, sentence in cases:
            with self.subTest(sentence):
                self.answers[address] = answer
                self.refused(sentence)

    def test_a_panel_that_is_not_right(self):
        releases = f"repos/{PANEL}/releases"
        only_cdx = {"id": 701, "name": "panel.cdx.json", "size": 2, "digest": "sha256:" + "0" * 64}
        no_file = [{"tag_name": f"build-{BEFORE}", "draft": False, "assets": [only_cdx]}]
        for answer in ([], no_file):
            with self.subTest("no panel in a release"):
                self.answers[releases] = answer
                self.refused(f"main of {PANEL} has no panel in a release")
        self.answers[releases] = [a_release(BEFORE)]
        for name, signed in (("another commit", {(sha256(FILE), PANEL, FIRST)}),
                             ("other bytes", {(sha256(b"other"), PANEL, BEFORE)}),
                             ("our own repository", {(sha256(FILE), OURS, BEFORE)})):
            with self.subTest("not signed: " + name):
                self.signed = signed
                self.refused(f"panel.tar.gz is not signed by main of {PANEL}")
        with self.subTest("other bytes"):
            self.files[700] = b"other bytes"
            self.refused("panel.tar.gz has arrived with other bytes")
        with self.subTest("too large"):
            self.asked.clear()
            big = {"id": 700, "name": "panel.tar.gz", "size": 200 * 1024 * 1024 + 1, "digest": "sha256:" + "0" * 64}
            self.answers[releases] = [{"tag_name": f"build-{BEFORE}", "draft": False, "assets": [big]}]
            self.refused("panel.tar.gz is too large")
            self.assertFalse(any("releases/assets" in q[-1] for q in self.asked))
        with self.subTest("another repository number"):
            self.parts["panel"]["id"] = 999
            self.refused(f"{PANEL} is another repository now")

    def test_only_a_run_of_main_makes_a_version(self):
        base = dict(self.env)
        cases = [
            ("a pull request", {"GITHUB_REF": "refs/pull/3/merge"}),
            ("another branch", {"GITHUB_REF": "refs/heads/dev"}),
            ("a workflow of another commit", {"GITHUB_WORKFLOW_SHA": BEFORE}),
            ("a workflow of another branch", {"GITHUB_WORKFLOW_REF": f"{OURS}/{RELEASE}@refs/heads/dev"}),
            ("a workflow of another repository", {"GITHUB_WORKFLOW_REF": f"other/{RELEASE}@refs/heads/main"}),
        ]
        for name, change in cases:
            with self.subTest(name):
                self.env = {**base, **change}
                self.refused("only a run of main makes a version")
                self.assertEqual(self.asked, [])

    def test_a_github_that_does_not_answer(self):
        with self.subTest("after two failures it goes on"):
            self.fails = 2
            self.good()
            self.assertEqual(self.slept, 70)
        with self.subTest("after three failures it is refused"):
            self.fails, self.slept = 3, 0
            self.refused(f"GitHub does not answer to repos/{OURS}/releases?per_page=100")
            self.assertEqual(self.slept, 70)

    def test_what_the_part_at_home_would_refuse(self):
        with self.subTest("machine from 4 to 3"):
            self.parts["machine"] = {"from": 4, "to": 3}
            self.refused("version.json is not right: the machine forms are not in order")
        with self.subTest("no panel in parts.json"):
            self.parts = {"epoch": 2, "machine": {"from": 3, "to": 4}}
            self.refused("a file or an answer is not right: KeyError('panel')")

    def test_a_night_without_anything_new(self):
        self.env["GITHUB_EVENT_NAME"] = "schedule"
        self.is_public(56, days=19)
        code, said = self.starts()
        self.assertEqual((code, said.splitlines()[-1]), (0, "Nothing is new since version 56"))
        self.assertEqual(sorted(p.name for p in self.folder.iterdir()), ["parts.json", "programs.tar.gz"])
        self.assertFalse(any("rules" in q[-1] or "actions" in q[-1] for q in self.asked))

    def test_a_night_with_something_new(self):
        self.env["GITHUB_EVENT_NAME"] = "schedule"
        cases = (("21 days old", {"days": 21}), ("other programs", {"programs": FIRST}),
                 ("another panel", {"panel": FIRST}))
        for number, (name, words) in enumerate(cases):
            with self.subTest(name):
                self.is_public(50 + number, **words)
                self.good()
        self.answers[f"repos/{OURS}/releases"] = []
        with self.subTest("nothing is public yet"):
            self.good()
        with self.subTest("a change of main, the last one of today"):
            self.env["GITHUB_EVENT_NAME"] = "push"
            self.is_public(53, days=0)
            self.good()

    def test_which_version_is_the_last_one(self):
        self.env["GITHUB_EVENT_NAME"] = "schedule"
        self.is_public(9, days=1, programs=FIRST, panel=FIRST)
        self.is_public(10, days=1)
        self.is_public(8, days=1, programs=FIRST, panel=FIRST)
        self.is_public(11, days=1, draft=True)
        others = ("version-11-old", "version-012", "build-12")
        self.answers[f"repos/{OURS}/releases"] += [{"tag_name": tag, "draft": False, "assets": []} for tag in others]
        code, said = self.starts()
        self.assertEqual(code, 0, said)
        self.assertEqual(said.splitlines()[-1], "Nothing is new since version 10")

    def test_a_number_is_used_once(self):
        for number in (57, 58):
            self.is_public(number)
            with self.subTest(number=number):
                self.refused(f"version {number} is public already, and this run has only the number 57")
        self.answers[f"repos/{OURS}/releases"] = []
        self.is_public(100, epoch=1)
        with self.subTest("an older epoch does not matter"):
            self.good()
        self.answers[f"repos/{OURS}/releases"] = []
        self.is_public(58)
        self.files[58] = b"other bytes"
        with self.subTest("version.json arrives with other bytes"):
            self.refused("version.json has arrived with other bytes")
