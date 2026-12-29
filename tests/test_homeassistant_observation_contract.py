"""Synthetic Home Assistant observation and optional MCP contract tests."""
import copy
import json
import os
from pathlib import Path
import sys
import tempfile
import unittest

from security.run_program import run_program
from homeassistant_reference import (
    MAX_FIXTURE_BYTES,
    SOURCE,
    decode_snapshot,
    load_homeassistant_snapshot,
    project_snapshot,
)
from mcp_reference import HOME_ASSISTANT_TOOL, response, validate_homeassistant_resource
from reconcile import load_fixture

ROOT = Path(__file__).resolve().parents[1]
FIXTURE = ROOT / "examples" / "homeassistant-state.synthetic.json"
TIMESTAMPS = {
    "last_changed": "2026-12-26T08:00:00.000000+00:00",
    "last_reported": "2026-12-26T09:46:39.000000+00:00",
    "last_updated": "2026-12-26T09:46:39.000000+00:00",
}


def state(value="on", **changes):
    result = {
        "entity_id": "sensor.demo_resource_status",
        "state": value,
        "attributes": {"synthetic_fixture": True},
        **TIMESTAMPS,
        "context": {"id": "synthetic", "parent_id": None, "user_id": None},
    }
    result.update(changes)
    return result


def snapshot(value="on", **changes):
    result = {
        "schema_version": 1,
        "synthetic": True,
        "captured_s": 1798278400,
        "as_of_s": 1798278405,
        "ttl_s": 30,
        "resource_id": "light.demo",
        "expected_entity_id": "sensor.demo_resource_status",
        "state": state(value),
    }
    result.update(changes)
    return result


def rpc(method, params=None, identifier=1):
    message = {"jsonrpc": "2.0", "id": identifier, "method": method}
    if params is not None:
        message["params"] = params
    return message


class HomeAssistantDecoderTests(unittest.TestCase):
    def test_fresh_opaque_resource_status_and_determinism(self):
        raw = snapshot()
        expected = {
            "schema_version": 1,
            "source": SOURCE,
            "synthetic": True,
            "captured_s": raw["captured_s"],
            "as_of_s": raw["as_of_s"],
            "ttl_s": raw["ttl_s"],
            "resource_status": {
                "id": "light.demo",
                "expected_entity_id": "sensor.demo_resource_status",
                "source_entity_id": "sensor.demo_resource_status",
                "quality": "fresh",
                "observed": "on",
                "observed_s": raw["captured_s"],
            },
        }
        self.assertEqual(project_snapshot(raw), expected)
        self.assertEqual(project_snapshot(copy.deepcopy(raw)), expected)
        self.assertEqual(decode_snapshot(raw)["resource_status"]["quality"], "available")

    def test_no_entity_domain_or_state_semantics_are_inferred(self):
        for value in ("opening", "0", "false", "", "Unknown", "UNAVAILABLE", "9" * 255):
            with self.subTest(value=value):
                raw = snapshot(value, resource_id="window.explicit_binding",
                               expected_entity_id="sensor.unrelated_domain")
                raw["state"]["entity_id"] = "sensor.unrelated_domain"
                status = project_snapshot(raw)["resource_status"]
                self.assertEqual(status["observed"], value)
                self.assertEqual(status["id"], "window.explicit_binding")
                self.assertEqual(status["expected_entity_id"], "sensor.unrelated_domain")
                self.assertEqual(status["source_entity_id"], "sensor.unrelated_domain")

    def test_absent_state_is_unknown_even_when_collection_is_fresh(self):
        decoded = decode_snapshot(snapshot(state=None))
        self.assertEqual(decoded["resource_status"], {
            "id": "light.demo",
            "expected_entity_id": "sensor.demo_resource_status",
            "source_entity_id": None,
            "quality": "missing", "observed": None,
            "observed_s": 1798278400,
        })
        projected = project_snapshot(snapshot(state=None))["resource_status"]
        self.assertEqual(projected["quality"], "unavailable")
        self.assertEqual(projected["expected_entity_id"], "sensor.demo_resource_status")
        self.assertIsNone(projected["source_entity_id"])
        self.assertIsNone(projected["observed"])
        with self.assertRaises(ValueError):
            decode_snapshot(snapshot(state=None, expected_entity_id="invalid"))

    def test_ha_unknown_and_unavailable_never_project_current_values(self):
        for value in ("unknown", "unavailable"):
            with self.subTest(value=value):
                status = project_snapshot(snapshot(value))["resource_status"]
                self.assertEqual(status["quality"], "unavailable")
                self.assertEqual(status["expected_entity_id"], "sensor.demo_resource_status")
                self.assertEqual(status["source_entity_id"], "sensor.demo_resource_status")
                self.assertIsNone(status["observed"])

    def test_returned_entity_mismatch_is_rejected_without_identity_echo(self):
        for returned in ("sensor.other_entity", "light.demo_resource_status"):
            with self.subTest(returned=returned):
                raw = snapshot()
                raw["state"]["entity_id"] = returned
                with self.assertRaises(ValueError) as caught:
                    decode_snapshot(raw)
                self.assertEqual(str(caught.exception), "invalid Home Assistant snapshot")
                self.assertNotIn(returned, str(caught.exception))

    def test_strict_stale_boundary_suppresses_value(self):
        raw = snapshot()
        raw["as_of_s"] = raw["captured_s"] + raw["ttl_s"] - 1
        self.assertEqual(project_snapshot(raw)["resource_status"]["quality"], "fresh")
        raw["as_of_s"] += 1
        decoded = decode_snapshot(raw)
        self.assertFalse(decoded["fresh"])
        self.assertEqual(decoded["resource_status"]["quality"], "stale")
        status = project_snapshot(raw)["resource_status"]
        self.assertEqual(status, {
            "id": "light.demo",
            "expected_entity_id": "sensor.demo_resource_status",
            "source_entity_id": "sensor.demo_resource_status",
            "quality": "stale", "observed": None,
            "observed_s": raw["captured_s"],
        })

    def test_unavailable_outranks_stale_collection(self):
        raw = snapshot("unavailable")
        raw["as_of_s"] += raw["ttl_s"]
        status = project_snapshot(raw)["resource_status"]
        self.assertEqual(status["quality"], "unavailable")
        self.assertIsNone(status["observed"])

    def test_ha_timestamps_never_set_collection_or_extend_freshness(self):
        baseline = project_snapshot(snapshot())
        changed = snapshot()
        changed["state"].update({
            "last_changed": "2020-01-01T00:00:00+00:00",
            "last_updated": "2020-01-01T00:00:00+00:00",
            "last_reported": "2030-01-01T00:00:00+00:00",
        })
        self.assertEqual(project_snapshot(changed), baseline)
        changed["as_of_s"] = changed["captured_s"] + changed["ttl_s"]
        status = project_snapshot(changed)["resource_status"]
        self.assertEqual(status["quality"], "stale")
        self.assertEqual(status["observed_s"], changed["captured_s"])
        self.assertIsNone(status["observed"])

    def test_documented_timestamp_subset_is_accepted(self):
        valid = (
            "2026-12-26T09:46:39Z",
            "2026-12-26T11:46:39+02:00",
            "2026-12-26T09:46:39.1+00:00",
            "2026-12-26T09:46:39.12+00:00",
            "2026-12-26T09:46:39.123+00:00",
            "2026-12-26T09:46:39.1234+00:00",
            "2026-12-26T09:46:39.12345+00:00",
            "2026-12-26T09:46:39.123456+00:00",
            "2026-12-26T09:46:39.1Z",
        )
        for key in TIMESTAMPS:
            for value in valid:
                with self.subTest(key=key, value=value):
                    raw = snapshot()
                    raw["state"][key] = value
                    self.assertEqual(project_snapshot(raw)["resource_status"]["quality"], "fresh")

    def test_invalid_or_naive_timestamps_are_rejected(self):
        invalid = (
            "2026-12-26T09:46:39", "2026-02-30T00:00:00Z",
            "2026-12-26 09:46:39+00:00", "not-a-time", "", 1, None, True,
        )
        for key in TIMESTAMPS:
            for value in invalid:
                with self.subTest(key=key, value=value):
                    raw = snapshot()
                    raw["state"][key] = value
                    with self.assertRaises(ValueError) as caught:
                        decode_snapshot(raw)
                    self.assertEqual(str(caught.exception), "invalid Home Assistant snapshot")

    def test_state_shape_is_exact_and_attributes_context_are_not_projected(self):
        for key in ("entity_id", "state", "attributes", "last_changed",
                    "last_reported", "last_updated", "context"):
            raw = snapshot()
            del raw["state"][key]
            with self.subTest(missing=key):
                with self.assertRaises(ValueError):
                    decode_snapshot(raw)
        raw = snapshot()
        raw["state"]["extra"] = "do-not-accept"
        with self.assertRaises(ValueError):
            decode_snapshot(raw)
        raw = snapshot()
        raw["state"]["attributes"] = {"private_marker": "never-project-this"}
        raw["state"]["context"] = {"private_marker": "never-project-this"}
        encoded = json.dumps(project_snapshot(raw))
        self.assertNotIn("private_marker", encoded)
        self.assertNotIn("never-project-this", encoded)
        for key in ("attributes", "context"):
            raw = snapshot()
            raw["state"][key] = []
            with self.subTest(invalid_container=key):
                with self.assertRaises(ValueError):
                    decode_snapshot(raw)

    def test_entity_id_boundaries_and_official_slug_form(self):
        raw = snapshot(expected_entity_id="d." + "a" * 253)
        raw["state"]["entity_id"] = "d." + "a" * 253
        self.assertEqual(project_snapshot(raw)["resource_status"]["quality"], "fresh")
        invalid = (
            "d." + "a" * 254, "sensor", "Sensor.demo", "sensor..demo",
            "sensor._demo", "sensor.demo_", "sen__sor.demo", "sensor.demo-name",
            ".demo", "sensor.", "", None, 1,
        )
        for value in invalid:
            with self.subTest(value=value):
                raw = snapshot(expected_entity_id=value)
                raw["state"]["entity_id"] = value
                with self.assertRaises(ValueError):
                    decode_snapshot(raw)

    def test_state_type_and_255_character_bound(self):
        raw = snapshot("x" * 256)
        with self.assertRaises(ValueError):
            decode_snapshot(raw)
        for value in (None, True, 1, 1.5, [], {}):
            with self.subTest(value=value):
                with self.assertRaises(ValueError):
                    decode_snapshot(snapshot(value))

    def test_explicit_resource_id_is_validated_not_derived(self):
        for value in ("nodot", ".empty", "bad id.demo", "", None, 1, True):
            with self.subTest(value=value):
                raw = snapshot(resource_id=value)
                with self.assertRaises(ValueError):
                    decode_snapshot(raw)

    def test_strict_envelope_validation(self):
        cases = []
        for key, value in (("schema_version", 2), ("schema_version", True),
                           ("synthetic", 1), ("captured_s", True),
                           ("as_of_s", 1.5), ("ttl_s", 0), ("ttl_s", -1)):
            raw = snapshot()
            raw[key] = value
            cases.append(raw)
        raw = snapshot()
        raw["as_of_s"] = raw["captured_s"] - 1
        cases.append(raw)
        raw = snapshot()
        raw["extra"] = {}
        cases.append(raw)
        raw = snapshot()
        del raw["ttl_s"]
        cases.append(raw)
        raw = snapshot()
        del raw["expected_entity_id"]
        cases.append(raw)
        for index, raw in enumerate(cases):
            with self.subTest(index=index):
                with self.assertRaises(ValueError) as caught:
                    decode_snapshot(raw)
                self.assertEqual(str(caught.exception), "invalid Home Assistant snapshot")
        with self.assertRaises(ValueError):
            decode_snapshot([])


class HomeAssistantAdmissionTests(unittest.TestCase):
    def test_example_fixture_loads_identically_under_optimized_python(self):
        expected = load_homeassistant_snapshot(FIXTURE)
        program = (
            "import json; from homeassistant_reference import load_homeassistant_snapshot; "
            f"print(json.dumps(load_homeassistant_snapshot({str(FIXTURE)!r}), sort_keys=True))"
        )
        completed = run_program(
            [sys.executable, "-O", "-c", program], cwd=ROOT,
            capture_output=True, text=True, timeout=10, check=False,
        )
        self.assertEqual(completed.returncode, 0, msg=completed.stdout + completed.stderr)
        self.assertEqual(json.loads(completed.stdout), expected)

    def test_actual_byte_bound_accepts_exact_and_rejects_oversize(self):
        content = json.dumps(snapshot(), separators=(",", ":")).encode("utf-8")
        with tempfile.TemporaryDirectory() as directory:
            exact = Path(directory) / "exact.json"
            exact.write_bytes(content + b" " * (MAX_FIXTURE_BYTES - len(content)))
            self.assertEqual(load_homeassistant_snapshot(exact)["resource_status"]["quality"], "fresh")
            oversize = Path(directory) / "oversize.json"
            marker = "raw-marker-not-in-error"
            oversize.write_bytes(content + (marker + " ").encode()
                                 + b" " * MAX_FIXTURE_BYTES)
            with self.assertRaises(ValueError) as caught:
                load_homeassistant_snapshot(oversize)
            self.assertEqual(str(caught.exception), "invalid Home Assistant snapshot")
            self.assertNotIn(marker, str(caught.exception))

    def test_malformed_duplicate_nonfinite_and_wrong_encoding_are_rejected(self):
        payloads = (
            b'{"duplicate":1,"duplicate":2}',
            b'{"value":NaN}',
            b'{"unterminated":',
            json.dumps(snapshot()).encode("utf-16"),
        )
        with tempfile.TemporaryDirectory() as directory:
            for index, payload in enumerate(payloads):
                path = Path(directory) / str(index)
                path.write_bytes(payload)
                with self.subTest(index=index):
                    with self.assertRaises(ValueError):
                        load_homeassistant_snapshot(path)

    def test_nesting_bound_and_nonregular_file_are_rejected(self):
        nested = current = {}
        for _ in range(70):
            current["nested"] = {}
            current = current["nested"]
        raw = snapshot()
        raw["state"]["attributes"] = nested
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "deep.json"
            path.write_text(json.dumps(raw), encoding="utf-8")
            with self.assertRaises(ValueError) as caught:
                load_homeassistant_snapshot(path)
            self.assertEqual(str(caught.exception), "invalid Home Assistant snapshot")
            if hasattr(os, "mkfifo"):
                fifo = Path(directory) / "fifo"
                os.mkfifo(fifo)
                with self.assertRaises(ValueError) as caught:
                    load_homeassistant_snapshot(fifo)
                self.assertEqual(str(caught.exception), "invalid Home Assistant snapshot")


class HomeAssistantMcpTests(unittest.TestCase):
    def setUp(self):
        self.config = load_fixture()
        self.projected = project_snapshot(snapshot())

    def test_optional_tool_inventory_and_readonly_annotations(self):
        without = response(rpc("tools/list"), self.config)
        self.assertEqual([tool["name"] for tool in without["result"]["tools"]],
                         ["reconcile_preview", "desired_state"])
        with_ha = response(rpc("tools/list"), self.config,
                           homeassistant=self.projected)
        tools = with_ha["result"]["tools"]
        self.assertEqual(tools[-1], HOME_ASSISTANT_TOOL)
        self.assertEqual(HOME_ASSISTANT_TOOL["annotations"], {
            "readOnlyHint": True, "destructiveHint": False,
            "idempotentHint": True, "openWorldHint": False,
        })
        self.assertEqual(HOME_ASSISTANT_TOOL["inputSchema"], {
            "type": "object", "properties": {}, "additionalProperties": False,
        })

    def test_observation_call_and_no_argument_or_action_paths(self):
        result = response(rpc("tools/call", {
            "name": "homeassistant_observation", "arguments": {},
        }), self.config, homeassistant=self.projected)
        self.assertEqual(result["result"]["structuredContent"], self.projected)
        rejected = response(rpc("tools/call", {
            "name": "homeassistant_observation",
            "arguments": {"entity_id": "sensor.demo_resource_status"},
        }), self.config, homeassistant=self.projected)
        self.assertEqual(rejected["error"]["code"], -32602)
        action = response(rpc("tools/call", {
            "name": "call_service", "arguments": {},
        }), self.config, homeassistant=self.projected)
        self.assertEqual(action["error"], {"code": -32601, "message": "tool unavailable"})

    def test_mcp_rejects_resource_missing_from_loaded_synthetic_config(self):
        validate_homeassistant_resource(self.config, self.projected)
        raw = snapshot(resource_id="sensor.foreign")
        foreign = project_snapshot(raw)
        with self.assertRaises(ValueError) as caught:
            validate_homeassistant_resource(self.config, foreign)
        self.assertEqual(str(caught.exception), "unknown Home Assistant resource binding")
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "foreign.json"
            path.write_text(json.dumps(raw), encoding="utf-8")
            completed = run_program(
                [sys.executable, "mcp_reference.py", "--config",
                 str(ROOT / "examples" / "synthetic.json"),
                 "--homeassistant-snapshot", str(path)],
                cwd=ROOT, capture_output=True, text=True, timeout=10, check=False,
            )
        self.assertEqual(completed.returncode, 2)
        self.assertNotIn("sensor.foreign", completed.stdout + completed.stderr)

    def test_mcp_accepts_explicit_valid_cross_domain_binding(self):
        raw = snapshot(resource_id="window.demo",
                       expected_entity_id="sensor.unrelated_domain")
        raw["state"]["entity_id"] = "sensor.unrelated_domain"
        projected = project_snapshot(raw)
        validate_homeassistant_resource(self.config, projected)
        self.assertEqual(projected["resource_status"]["id"], "window.demo")
        self.assertEqual(projected["resource_status"]["source_entity_id"],
                         "sensor.unrelated_domain")

    def test_planner_preview_is_unchanged_by_optional_bridge(self):
        baseline = response(rpc("tools/call", {
            "name": "reconcile_preview", "arguments": {},
        }), self.config)
        bridged = response(rpc("tools/call", {
            "name": "reconcile_preview", "arguments": {},
        }), self.config, homeassistant=self.projected)
        self.assertEqual(bridged, baseline)

    def test_malformed_optional_startup_fails_without_raw_echo(self):
        marker = "raw-startup-marker"
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "bad.json"
            path.write_text('{"state":"' + marker + '"}', encoding="utf-8")
            completed = run_program(
                [sys.executable, "mcp_reference.py", "--config",
                 str(ROOT / "examples" / "synthetic.json"),
                 "--homeassistant-snapshot", str(path)],
                cwd=ROOT, capture_output=True, text=True, timeout=10, check=False,
            )
        self.assertEqual(completed.returncode, 2)
        self.assertNotIn(marker, completed.stdout + completed.stderr)


if __name__ == "__main__":
    unittest.main()
