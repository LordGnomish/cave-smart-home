import copy
import json
from pathlib import Path
import sys
import tempfile
import unittest

from security.run_program import run_program
from hue_reference import decode_snapshot, load_hue_snapshot

ROOT = Path(__file__).resolve().parents[1]
FIXTURE = ROOT / "examples/hue-snapshot.synthetic.json"


class HueDecoder(unittest.TestCase):
    def setUp(self):
        self.raw = json.loads(FIXTURE.read_text())
        self.entries = self.raw["response"]["data"]
    def output(self, suffix):
        return next(e for e in decode_snapshot(self.raw)["entities"] if e["id"].endswith(suffix))
    def test_normalization_and_missing_connectivity(self):
        light = self.output("000002")
        self.assertEqual(light["state"], {"on": True, "brightness_percent": 35.5})
        self.assertEqual(light["capabilities"], ["on", "dimming"])
        self.assertEqual(light["availability"], "available")
        unknown = self.output("000007")
        self.assertEqual(unknown["availability"], "unknown")
        self.assertIsNone(unknown["state"])
        room = self.output("000004")
        self.assertEqual(room["members"], [light["id"]])
        self.assertEqual(room["availability"], "available")
        self.assertEqual(self.output("000005")["state"]["on"], True)
    def test_stale_boundary_and_future_reject(self):
        self.raw["as_of_s"] = 1025
        for e in decode_snapshot(self.raw)["entities"]:
            self.assertFalse(e["fresh"])
            self.assertEqual(e["availability"], "stale")
            self.assertIsNone(e.get("state"))
        self.raw["as_of_s"] = 994
        with self.assertRaises(ValueError):
            decode_snapshot(self.raw)
    def test_disconnected_and_partial_group(self):
        self.entries[2]["status"] = "disconnected"
        self.assertEqual(self.output("000002")["availability"], "unavailable")
        self.assertEqual(self.output("000004")["availability"], "unavailable")
        self.assertIsNone(self.output("000005")["state"])
        self.entries[2]["status"] = "connected"
        self.entries[3]["children"].append({"rtype": "device", "rid": self.entries[5]["id"]})
        self.assertEqual(self.output("000005")["availability"], "unknown")
        self.assertIsNone(self.output("000005")["state"])
    def test_no_inference_from_partial_device(self):
        self.entries.pop(0)
        self.assertIsNone(self.output("000002")["state"])
    def test_unknown_resource_does_not_expose_metadata(self):
        self.entries.append({"id":"00000000-0000-4000-8000-000000000099","type":"future_capability","metadata":{"name":"private-placeholder"}})
        self.assertNotIn("private-placeholder", json.dumps(decode_snapshot(self.raw)))
    def test_group_owner_bridge_home_is_conservatively_unknown(self):
        self.entries[4]["owner"]["rtype"] = "bridge_home"
        self.assertEqual(self.output("000005")["availability"], "unknown")
        self.assertIsNone(self.output("000005")["state"])
    def test_bad_values_and_duplicate_ids_rejected(self):
        mutations = [
            lambda e: e[1]["on"].update(on="false"),
            lambda e: e[1]["dimming"].update(brightness=True),
            lambda e: e[1]["dimming"].update(brightness=101),
            lambda e: e[1]["dimming"].update(brightness=float("nan")),
            lambda e: e[1]["owner"].update(rid="not-uuid"),
            lambda e: e.append(copy.deepcopy(e[0])),
            lambda e: e.append(dict(e[2],id="00000000-0000-4000-8000-000000000099")),
        ]
        for mutate in mutations:
            with self.subTest(mutation=mutate):
                snapshot = copy.deepcopy(self.raw)
                mutate(snapshot["response"]["data"])
                with self.assertRaises(ValueError):
                    decode_snapshot(snapshot)
    def test_errors_envelope_rejected(self):
        self.raw["response"]["errors"] = [{"description":"synthetic error"}]
        with self.assertRaises(ValueError):
            decode_snapshot(self.raw)
    def test_deterministic_order(self):
        expected = decode_snapshot(self.raw)
        self.entries.reverse()
        self.assertEqual(decode_snapshot(self.raw), expected)
    def test_duplicate_json_field_rejected(self):
        with tempfile.TemporaryDirectory() as tmp:
            p = Path(tmp)/"bad.json"
            p.write_text('{"schema_version":1,"schema_version":1}')
            with self.assertRaises(ValueError):
                load_hue_snapshot(p)

    def test_explicit_synthetic_and_bounded_input(self):
        for value in (False, 1, "true"):
            snapshot = copy.deepcopy(self.raw)
            snapshot["synthetic"] = value
            with self.assertRaises(ValueError):
                decode_snapshot(snapshot)
        with tempfile.TemporaryDirectory() as tmp:
            p = Path(tmp)/"large.json"
            p.write_bytes(b" "*524289)
            with self.assertRaises(ValueError):
                load_hue_snapshot(p)


class HueWire(unittest.TestCase):
    def test_stdio_tool_is_read_only_and_optional(self):
        base = [sys.executable, str(ROOT/"mcp_reference.py"), "--config", str(ROOT/"examples/synthetic.json")]
        requests = [
            {"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25"}},
            {"jsonrpc":"2.0","method":"notifications/initialized"},
            {"jsonrpc":"2.0","id":2,"method":"tools/list"},
            {"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"hue_observations","arguments":{}}},
            {"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"hue_observations","arguments":{"set_on":False}}},
            {"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"hue_set_state","arguments":{}}},
        ]
        def run(args):
            proc = run_program(args, input="\n".join(map(json.dumps, requests))+"\n",
                               text=True,capture_output=True,check=True,timeout=5)
            self.assertEqual(proc.stderr, "")
            return [json.loads(x) for x in proc.stdout.splitlines()]
        responses = run(base)
        self.assertNotIn("hue_observations", [t["name"] for t in responses[1]["result"]["tools"]])
        self.assertIn("error", responses[2])
        responses = run(base + ["--hue-snapshot", str(FIXTURE)])
        tool = next(t for t in responses[1]["result"]["tools"] if t["name"] == "hue_observations")
        self.assertTrue(tool["annotations"]["readOnlyHint"])
        self.assertFalse(tool["annotations"]["destructiveHint"])
        self.assertEqual(json.loads(responses[2]["result"]["content"][0]["text"]),load_hue_snapshot(FIXTURE))
        self.assertIn("error", responses[3])
        self.assertIn("error", responses[4])
    def test_invalid_wire_and_oversized_input(self):
        base = [sys.executable, str(ROOT/"mcp_reference.py"), "--config", str(ROOT/"examples/synthetic.json")]
        req = ['{"jsonrpc":"2.0","id":1,"id":2,"method":"ping"}',
               '{"jsonrpc":"2.0","id":true,"method":"tools/list"}',
               'x'*65537,
               '{"jsonrpc":"2.0","id":3,"method":"ping"}']
        proc = run_program(base, input="\n".join(req)+"\n",text=True,capture_output=True,check=True,timeout=5)
        responses = [json.loads(r) for r in proc.stdout.splitlines()]
        self.assertEqual([r["error"]["code"] for r in responses],[-32700,-32600])

    def test_invalid_snapshot_stops_before_mcp_service(self):
        with tempfile.TemporaryDirectory() as tmp:
            p = Path(tmp)/"bad.json"
            p.write_text('{}')
            proc = run_program([sys.executable,str(ROOT/"mcp_reference.py"),"--config",str(ROOT/"examples/synthetic.json"),"--hue-snapshot",str(p)],
                               input="",text=True,capture_output=True,timeout=5)
            self.assertEqual(proc.returncode,2)
            self.assertEqual(proc.stdout,"")


if __name__ == "__main__":
    unittest.main()
