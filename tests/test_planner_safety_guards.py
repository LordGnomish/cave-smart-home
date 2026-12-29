"""Test-only safety-guard slice on top of commit 331e7f67.

Scope pinned by Dot on PR #1: a stale observation, an unclear device identity
or a competing controller can never produce a plan; an unknown state value is
rejected instead of being coerced into a concrete (e.g. "off") state.
Production code is unchanged.
"""
import copy
import json
from pathlib import Path
import sys
import tempfile
import unittest

from security.run_program import run_program
from reconcile import load_config, load_fixture, plan

ROOT = Path(__file__).resolve().parents[1]


class GuardCase(unittest.TestCase):
    def setUp(self):
        self.fixture = load_fixture()
        self.window = self.fixture["resources"][0]

    def decide(self, resource_id="window.demo"):
        return next(r for r in plan(self.fixture) if r["id"] == resource_id)

    def assert_blocked(self, decision, reason):
        self.assertEqual(decision["decision"], "blocked")
        self.assertEqual(decision["reason"], reason)
        self.assertNotIn("proposal_id", decision)
        self.assertNotIn("desired", decision)
        self.assertNotIn("valid_until_s_exclusive", decision)
        self.assertNotIn("controller", decision)


class StaleObservation(GuardCase):
    def test_stale_observation_blocked_without_proposal_fields(self):
        for timestamp in (940, 1001, 0):
            self.window["observed_s"] = timestamp
            self.assert_blocked(self.decide(), "stale-observation")

    def test_stale_beats_converged(self):
        self.window["observed"] = "open"
        for timestamp in (940, 1001):
            self.window["observed_s"] = timestamp
            self.assert_blocked(self.decide(), "stale-observation")

    def test_stale_safety_gate_blocked(self):
        self.window["gates_s"] = 940
        self.assert_blocked(self.decide(), "stale-safety")


class UnclearIdentity(GuardCase):
    def test_invalid_ids_blocked_as_invalid_resource(self):
        for bad_id in ("window", "window.", "window.demo extra",
                       "w" * 65, "window.demoé", "window/demo"):
            fixture = copy.deepcopy(self.fixture)
            fixture["resources"][0]["id"] = bad_id
            decision = next(r for r in plan(fixture) if r["id"] == "invalid")
            self.assert_blocked(decision, "invalid-resource")

    def test_duplicate_owner_blocked(self):
        self.fixture["resources"].append(copy.deepcopy(self.window))
        self.assert_blocked(self.decide(), "duplicate-owner")

    def test_unknown_kind_blocked(self):
        self.window["id"] = "camera.demo"
        self.assert_blocked(self.decide("camera.demo"), "unknown-resource-kind")


class CompetingController(GuardCase):
    def test_wrong_owner_or_domain_blocked(self):
        self.window["owner"] = "AI"
        self.assert_blocked(self.decide(), "wrong-controller")
        self.window["owner"] = "HA"
        self.window["domain"] = "AI"
        self.assert_blocked(self.decide(), "wrong-controller")


class UnknownState(GuardCase):
    def test_unknown_state_value_never_becomes_concrete(self):
        for value in ("ajar", "", None, False, 0, ["closed"], {"state": "closed"}):
            self.window["observed"] = value
            self.assert_blocked(self.decide(), "invalid-state")

    def test_unknown_state_sweep_all_resources(self):
        for resource in self.fixture["resources"]:
            fixture = load_fixture()
            target = next(r for r in fixture["resources"]
                          if r["id"] == resource["id"])
            target["observed"] = "unknown"
            decision = next(r for r in plan(fixture) if r["id"] == resource["id"])
            self.assert_blocked(decision, "invalid-state")

    def test_unknown_never_produces_actuation_anywhere(self):
        self.window["observed"] = None
        decisions = plan(self.fixture)
        self.assertTrue(all(d["decision"] in ("blocked", "noop") for d in decisions))
        self.assertNotIn("proposal-only", [d["decision"] for d in decisions])


class GuardComposition(GuardCase):
    def test_simultaneous_violations_still_blocked(self):
        cases = [
            (("observed_s", 940), ("owner", "AI")),
            (("observed_s", 940), ("hold", True)),
            (("owner", "AI"), ("pending", True)),
            (("observed", None), ("observed_s", 940)),
        ]
        for mutations in cases:
            fixture = load_fixture()
            window = fixture["resources"][0]
            for field, value in mutations:
                window[field] = value
            decision = next(r for r in plan(fixture) if r["id"] == "window.demo")
            self.assertEqual(decision["decision"], "blocked")
            self.assertNotIn("proposal_id", decision)

    def test_safe_drift_is_the_only_proposing_reason(self):
        decisions = plan(self.fixture)
        proposing = [d for d in decisions if d["decision"] == "proposal-only"]
        self.assertEqual([d["id"] for d in proposing], ["window.demo"])
        for decision in proposing:
            self.assertEqual(decision["reason"], "safe-drift")
            self.assertIn("proposal_id", decision)
        blocked = [d for d in decisions if d["decision"] == "blocked"]
        self.assertEqual(blocked, [])

    def test_blocked_plan_has_no_proposal_when_serialized(self):
        self.window["observed_s"] = 940
        payload = json.dumps(plan(self.fixture))
        self.assertNotIn("proposal_id", payload)
        self.assertNotIn("safe-drift", payload)


class ExternalConfigGuards(unittest.TestCase):
    def test_invalid_identity_rejected_at_startup(self):
        fixture = load_fixture()
        fixture["resources"][0]["id"] = "window"
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "ambiguous.json"
            path.write_text(json.dumps(fixture))
            with self.assertRaises(ValueError):
                load_config(path)
            for entry in ("reconcile.py", "mcp_reference.py"):
                run = run_program([sys.executable, str(ROOT / entry),
                                   "--config", str(path)],
                                  input="", text=True, capture_output=True,
                                  timeout=5)
                self.assertEqual(run.returncode, 2)
                self.assertEqual(run.stdout, "")


if __name__ == "__main__":
    unittest.main()
