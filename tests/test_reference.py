import copy
import json
from pathlib import Path
import subprocess
import tempfile
import sys
import unittest

from reconcile import load_config, load_fixture, plan

ROOT = Path(__file__).resolve().parents[1]


class Policy(unittest.TestCase):
    def setUp(self):
        self.fixture = load_fixture()
        self.window = self.fixture["resources"][0]

    def get(self):
        return next(r for r in plan(self.fixture) if r["id"] == "window.demo")

    def test_manual_drift(self):
        result = self.get()
        self.assertEqual(result["decision"], "proposal-only")
        self.assertEqual(result["desired"], "open")
        self.assertEqual(result["expected_revision"], 4)
        self.assertEqual(result["valid_until_s_exclusive"], 1050)

    def test_hold(self):
        self.window["hold"] = True
        self.assertEqual(self.get()["reason"], "owner-hold")

    def test_stale_and_future(self):
        for timestamp in (940, 1001, 0):
            self.window["observed_s"] = timestamp
            self.assertEqual(self.get()["reason"], "stale-observation")

    def test_no_reopen_in_rain_or_darkness(self):
        for gate in ("weather_safe", "daylight"):
            self.window["gates"] = {"weather_safe": True, "daylight": True}
            self.window["gates"][gate] = False
            self.assertEqual(self.get()["reason"], "safety-gate")

    def test_stale_and_unknown_safety(self):
        self.window["gates_s"] = 940
        self.assertEqual(self.get()["reason"], "stale-safety")
        self.window["gates"] = {}
        self.assertEqual(self.get()["reason"], "unknown-safety")

    def test_pending(self):
        self.window["pending"] = True
        self.assertEqual(self.get()["reason"], "outstanding-proposal")

    def test_single_writer(self):
        self.window["owner"] = "AI"
        self.assertEqual(self.get()["reason"], "wrong-controller")
        self.fixture["resources"].append(copy.deepcopy(self.window))
        self.assertEqual(self.get()["reason"], "duplicate-owner")

    def test_converged(self):
        self.window["observed"] = "open"
        self.assertEqual(self.get()["decision"], "noop")

    def test_malformed_observation_and_hold_fail_closed(self):
        self.window["observed"] = None
        self.assertEqual(self.get()["reason"], "invalid-state")
        self.window["observed"] = "closed"
        self.window["hold"] = "false"
        self.assertEqual(self.get()["reason"], "invalid-intent")

    def test_determinism_and_generation(self):
        original = self.get()["proposal_id"]
        self.fixture["resources"].reverse()
        self.assertEqual(self.get()["proposal_id"], original)
        self.fixture["generation"] += 1
        self.assertNotEqual(self.get()["proposal_id"], original)

    def test_revision_invalidates_proposal(self):
        original = self.get()["proposal_id"]
        self.window["revision"] += 1
        self.assertNotEqual(self.get()["proposal_id"], original)

    def test_energy_never_actuates(self):
        self.fixture["resources"][-1]["desired"] = "charge"
        result = next(r for r in plan(self.fixture) if r["id"] == "energy.demo")
        self.assertEqual(result["reason"], "invalid-state")


class ExternalConfig(unittest.TestCase):
    def test_external_config_used_by_cli_and_mcp(self):
        fixture = load_fixture()
        fixture["generation"] = 42
        fixture["resources"][0]["id"] = "window.another"
        fixture["resources"][0]["hold"] = True
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "deployment.json"
            path.write_text(json.dumps(fixture))
            cli = subprocess.run(
                [sys.executable, str(ROOT / "reconcile.py"), "--config", str(path)],
                capture_output=True, text=True, check=True, timeout=5)
            self.assertEqual(json.loads(cli.stdout), plan(fixture))
            reqs = [
                {"jsonrpc":"2.0","id":0,"method":"tools/list"},
                {"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25"}},
                {"jsonrpc":"2.0","method":"notifications/initialized"},
                {"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"desired_state"}},
                {"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"reconcile_preview"}},
            ]
            mcp = subprocess.run(
                [sys.executable, str(ROOT / "mcp_reference.py"), "--config", str(path)],
                input="\n".join(map(json.dumps, reqs))+"\n", text=True,
                capture_output=True, check=True, timeout=5)
            messages = [json.loads(r) for r in mcp.stdout.splitlines()]
            self.assertEqual(messages[0]["error"]["code"], -32000)
            self.assertEqual(messages[1]["result"]["protocolVersion"], "2025-11-25")
            replies = [json.loads(r["result"]["content"][0]["text"]) for r in messages[2:]]
            self.assertEqual(replies[0]["generation"], 42)
            self.assertEqual(replies[0]["resources"][0]["id"], "window.another")
            self.assertNotIn("observed_s", replies[0]["resources"][0])
            self.assertEqual(replies[1], plan(fixture))

    def test_invalid_schema_rejected_at_startup(self):
        fixture = load_fixture()
        fixture["resources"][0]["hold"] = True
        fixture["resources"][0]["gates"] = {}
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "invalid.json"
            path.write_text(json.dumps(fixture))
            with self.assertRaises(ValueError):
                load_config(path)
            for entry in ("reconcile.py", "mcp_reference.py"):
                run = subprocess.run([sys.executable, str(ROOT / entry), "--config", str(path)],
                                     input="", text=True, capture_output=True, timeout=5)
                self.assertEqual(run.returncode, 2)
                self.assertEqual(run.stdout, "")

    def test_duplicate_json_field_rejected(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "duplicate.json"
            path.write_text('{"schema_version":1,"schema_version":1,"generation":1,"now_s":0,"resources":[]}')
            with self.assertRaises(ValueError):
                load_config(path)

    def test_duplicate_resource_rejected(self):
        fixture = load_fixture()
        fixture["resources"].append(copy.deepcopy(fixture["resources"][0]))
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "duplicate.json"
            path.write_text(json.dumps(fixture))
            with self.assertRaises(ValueError):
                load_config(path)

    def test_explicit_config_required(self):
        run = subprocess.run([sys.executable, str(ROOT / "reconcile.py")],
                             text=True, capture_output=True, timeout=5)
        self.assertEqual(run.returncode, 2)
        self.assertIn("--config", run.stderr)


class Wire(unittest.TestCase):
    def test_stdio_read_only(self):
        req = [
            {"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2025-11-25"}},
            {"jsonrpc": "2.0", "method": "notifications/initialized"},
            {"jsonrpc": "2.0", "id": 2, "method": "tools/list"},
            {"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {"name": "reconcile_preview", "arguments": {}}},
            {"jsonrpc": "2.0", "id": 4, "method": "tools/call", "params": {"name": "commit", "arguments": {}}},
            {"jsonrpc": "2.0", "id": 5, "method": "tools/call", "params": {"name": "desired_state", "arguments": {"write": True}}},
        ]
        run = subprocess.run([sys.executable, str(ROOT / "mcp_reference.py"), "--config", str(ROOT / "examples" / "synthetic.json")],
                             input="\n".join(map(json.dumps, req)) + "\n",
                             text=True, capture_output=True, check=True, timeout=5)
        self.assertEqual(run.stderr, "")
        replies = [json.loads(line) for line in run.stdout.splitlines()]
        self.assertEqual([r["id"] for r in replies], [1, 2, 3, 4, 5])
        self.assertEqual(replies[0]["result"]["protocolVersion"], "2025-11-25")
        self.assertTrue(all(t["annotations"]["readOnlyHint"] for t in replies[1]["result"]["tools"]))
        self.assertEqual(json.loads(replies[2]["result"]["content"][0]["text"]), plan(load_fixture()))
        self.assertIn("error", replies[3])
        self.assertIn("error", replies[4])


if __name__ == "__main__":
    unittest.main()
