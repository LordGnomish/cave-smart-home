"""Synthetic go-e local API v2 decoder and read-only MCP contract tests."""
import copy
import json
from pathlib import Path
import stat
import sys
import tempfile
from types import SimpleNamespace
import unittest
from unittest import mock

from security.run_program import run_program
from tests.admission_support import assert_fifo_rejected
from goe_reference import (
    MAX_FIXTURE_BYTES,
    MAX_RESPONSE_KEYS,
    decode_snapshot,
    load_goe_snapshot,
)

ROOT = Path(__file__).resolve().parents[1]
FIXTURE = ROOT / "examples/goe-status.synthetic.json"
GEMINI_V4_FIXTURE = ROOT / "examples/goe-status-gemini-v4.synthetic.json"
CONFIG = ROOT / "examples/synthetic.json"


class GoeDecoder(unittest.TestCase):
    def setUp(self):
        self.raw = json.loads(FIXTURE.read_text())
        self.response = self.raw["response"]

    def decoded(self, snapshot=None):
        return decode_snapshot(snapshot if snapshot is not None else self.raw)

    def observation(self, key, snapshot=None):
        return self.decoded(snapshot)["observations"][key]

    def reject_response_value(self, key, value):
        snapshot = copy.deepcopy(self.raw)
        snapshot["response"][key] = value
        with self.assertRaises(ValueError):
            self.decoded(snapshot)

    def test_clock_boundary_matrix(self):
        maximum = 2**63 - 1
        values = (False, True, None, "1", 1.0, -1, 0, 1, 2, maximum - 1, maximum, maximum + 1)
        for captured in values:
            for as_of in values:
                for ttl in values:
                    with self.subTest(captured=captured, as_of=as_of, ttl=ttl):
                        raw = copy.deepcopy(self.raw)
                        raw.update(captured_s=captured, as_of_s=as_of, ttl_s=ttl)
                        valid = (all(type(v) is int and 0 <= v <= maximum
                                     for v in (captured, as_of, ttl))
                                 and ttl > 0 and captured <= as_of)
                        if not valid:
                            with self.assertRaisesRegex(ValueError, "^invalid go-e snapshot$"):
                                decode_snapshot(raw)
                            continue
                        decoded = decode_snapshot(raw)
                        fresh = as_of - captured < ttl
                        self.assertIs(decoded["fresh"], fresh)
                        if not fresh:
                            self.assertTrue(all(o["quality"] == "stale" and o["value"] is None
                                                for o in decoded["observations"].values()))

    def test_documented_normalization_units_and_variant(self):
        decoded = self.decoded()
        self.assertEqual(decoded["source"], "go-e-local-api-v2-simulation")
        self.assertEqual(decoded["model"], "go-eCharger Home+")
        self.assertEqual(decoded["firmware"], "60.4")
        self.assertEqual(decoded["variant"], {"nominal_power_kw": 22, "max_current_a": 32})
        expected = {
            "total_energy": (123456, "Wh"),
            "since_connection_energy": (3456.5, "Wh"),
            "grid_power": (-1250.5, "W"),
            "pv_power": (4200.0, "W"),
            "allowed_charge_current": (16, "A"),
            "grid_frequency": (50.02, "Hz"),
        }
        for key, (value, unit) in expected.items():
            with self.subTest(key=key):
                self.assertEqual(self.observation(key),
                                 {"quality": "available", "value": value, "unit": unit})
        self.assertEqual(self.observation("battery_power"),
                         {"quality": "unavailable", "value": None, "unit": "W"})
        self.assertEqual(self.observation("charge_permission"),
                         {"quality": "available", "value": True})
        self.assertEqual(self.observation("adapter_16a_used"),
                         {"quality": "available", "value": False})
        self.assertEqual(self.observation("charger_reported_car_state"),
                         {"quality": "available", "value": "charging", "code": 2})

    def test_partial_response_has_explicit_missing_without_inference(self):
        for key in ("wh", "pgrid", "ppv", "acu", "alw", "adi", "fhz", "car"):
            self.response.pop(key)
        observations = self.decoded()["observations"]
        for key in ("since_connection_energy", "grid_power", "pv_power",
                    "allowed_charge_current", "grid_frequency"):
            self.assertEqual(observations[key]["quality"], "missing")
            self.assertIsNone(observations[key]["value"])
        for key in ("charge_permission", "adapter_16a_used",
                    "charger_reported_car_state"):
            self.assertEqual(observations[key], {"quality": "missing", "value": None})
        self.assertEqual(observations["total_energy"]["value"], 123456)

    def test_optional_null_unavailable_differs_from_missing(self):
        for key, output, unit in (("pgrid", "grid_power", "W"),
                                  ("ppv", "pv_power", "W"),
                                  ("acu", "allowed_charge_current", "A"),
                                  ("fhz", "grid_frequency", "Hz")):
            with self.subTest(key=key):
                snapshot = copy.deepcopy(self.raw)
                snapshot["response"][key] = None
                self.assertEqual(self.observation(output, snapshot),
                                 {"quality": "unavailable", "value": None, "unit": unit})
        self.response["car"] = None
        self.assertEqual(self.observation("charger_reported_car_state"),
                         {"quality": "unavailable", "value": None})
        for key in ("eto", "wh", "alw", "adi"):
            self.reject_response_value(key, None)

    def test_strict_stale_boundary_suppresses_every_value(self):
        self.raw["as_of_s"] = self.raw["captured_s"] + self.raw["ttl_s"] - 1
        self.assertTrue(self.decoded()["fresh"])
        self.assertEqual(self.observation("total_energy")["value"], 123456)
        self.raw["as_of_s"] += 1
        decoded = self.decoded()
        self.assertFalse(decoded["fresh"])
        for key, observation in decoded["observations"].items():
            with self.subTest(key=key):
                self.assertEqual(observation["quality"], "stale")
                self.assertIsNone(observation["value"])
                self.assertNotIn("code", observation)
        self.assertNotIn("123456", json.dumps(decoded["observations"]))
        self.assertNotIn("charging", json.dumps(decoded["observations"]))

    def test_malformed_supported_values_reject_even_when_stale(self):
        self.raw["as_of_s"] = self.raw["captured_s"] + self.raw["ttl_s"]
        for key in ("eto", "wh", "pgrid", "acu", "alw", "fhz", "car"):
            snapshot = copy.deepcopy(self.raw)
            snapshot["response"][key] = "malformed"
            with self.subTest(key=key), self.assertRaises(ValueError):
                self.decoded(snapshot)

    def test_energy_and_power_numeric_validation(self):
        for key in ("eto", "wh"):
            for value in (True, -1, "1", float("nan"), float("inf")):
                with self.subTest(key=key, value=value):
                    self.reject_response_value(key, value)
        self.reject_response_value("eto", 1.5)
        self.response["wh"] = 1.5
        self.assertEqual(self.observation("since_connection_energy")["value"], 1.5)
        self.response["wh"] = 3456.5
        self.reject_response_value("eto", 2**64)
        for key in ("pgrid", "ppv", "pakku"):
            for value in (True, "1", float("nan"), float("inf"), 10**10000):
                with self.subTest(key=key, value=value):
                    self.reject_response_value(key, value)
            self.response[key] = 0
            self.assertEqual(self.observation({"pgrid": "grid_power", "ppv": "pv_power",
                                               "pakku": "battery_power"}[key])["value"], 0)

    def test_current_frequency_and_boolean_validation(self):
        for key in ("acu", "cbl"):
            self.response["fwv"] = "59.4"
            for value in (True, -1, 1.5, 2**31, "16"):
                with self.subTest(key=key, value=value):
                    self.reject_response_value(key, value)
        for value in (-0.1, True, "50", float("nan"), float("inf")):
            self.reject_response_value("fhz", value)
        self.response["fhz"] = 0
        self.assertEqual(self.observation("grid_frequency"),
                         {"quality": "unknown", "value": None, "unit": "Hz"})
        for key in ("alw", "adi"):
            for value in (0, 1, "true", [], {}):
                with self.subTest(key=key, value=value):
                    self.reject_response_value(key, value)

    def test_raw_car_states_are_firmware_bound_not_inferred(self):
        labels = {0: "unknown_or_error", 1: "idle", 2: "charging",
                  3: "wait_car", 4: "complete", 5: "error"}
        for code, label in labels.items():
            self.response["car"] = code
            self.assertEqual(self.observation("charger_reported_car_state"),
                             {"quality": "available", "value": label, "code": code})
        self.response["car"] = 6
        self.assertEqual(self.observation("charger_reported_car_state")["value"],
                         "initializing")
        self.response["fwv"] = "60.3"
        self.assertEqual(self.observation("charger_reported_car_state"),
                         {"quality": "unknown", "value": None, "code": 6})
        for value in (True, -1, 256, 1.5, "2"):
            self.reject_response_value("car", value)

    def test_unknown_fields_and_command_keys_are_ignored(self):
        self.response.update({
            "nrg": "not-decoded-because-units-are-unspecified",
            "err": {"conflicting": "enum"},
            "typ": {"not": "a-model-mapping"},
            "amp": 32,
            "frc": 2,
            "future": {"nested": [1, 2, 3]},
        })
        encoded = json.dumps(self.decoded())
        for key in ("nrg", "err", "typ", "amp", "frc", "future", "nested"):
            self.assertNotIn(key, encoded)
        self.assertNotIn("not-decoded", encoded)

    def test_firmware_field_matrix_and_exact_model_support(self):
        for firmware in ("59.4", "60.2"):
            self.response.update(fwv=firmware, cbl=32)
            self.assertEqual(self.observation("cable_current_limit"),
                             {"quality": "available", "value": 32, "unit": "A"})
            self.response.pop("cbl")
            self.assertEqual(self.observation("cable_current_limit")["quality"], "missing")
        for firmware in ("60.3", "60.4"):
            self.response.update(fwv=firmware, cbl="unsupported-is-ignored")
            self.assertNotIn("cable_current_limit", self.decoded()["observations"])
        for firmware in ("60.5", "59", "latest", "", 60.4, None):
            self.reject_response_value("fwv", firmware)
        for model in ("go-eCharger_V4", "go-eCharger_V5", "go-eCharger Gemini", "Home+"):
            snapshot = copy.deepcopy(self.raw)
            snapshot["model"] = model
            with self.subTest(model=model), self.assertRaises(ValueError):
                self.decoded(snapshot)

    def test_variant_and_envelope_validation(self):
        for variant in (True, 0, 10, 12, 33, "11", None):
            self.reject_response_value("var", variant)
        self.response["var"] = 11
        self.assertEqual(self.decoded()["variant"],
                         {"nominal_power_kw": 11, "max_current_a": 16})
        invalid = [
            ("synthetic", False), ("schema_version", 2), ("model", None),
            ("charger", "Demo"), ("charger", "-demo"), ("charger", "a" * 64),
            ("captured_s", -1), ("as_of_s", -1), ("ttl_s", 0), ("ttl_s", -1),
            ("captured_s", True), ("as_of_s", 2**63),
        ]
        for key, value in invalid:
            snapshot = copy.deepcopy(self.raw)
            snapshot[key] = value
            with self.subTest(key=key, value=value), self.assertRaises(ValueError):
                self.decoded(snapshot)
        snapshot = copy.deepcopy(self.raw)
        snapshot["as_of_s"] = snapshot["captured_s"] - 1
        with self.assertRaises(ValueError):
            self.decoded(snapshot)
        snapshot = copy.deepcopy(self.raw)
        snapshot["extra"] = True
        with self.assertRaises(ValueError):
            self.decoded(snapshot)

    def test_response_key_bound_and_determinism(self):
        index = 0
        while len(self.response) < MAX_RESPONSE_KEYS:
            self.response[f"unknown_{index}"] = index
            index += 1
        expected = self.decoded()
        self.assertEqual(len(self.response), MAX_RESPONSE_KEYS)
        self.response["one_too_many"] = True
        with self.assertRaises(ValueError):
            self.decoded()
        self.response.pop("one_too_many")
        reversed_snapshot = copy.deepcopy(self.raw)
        reversed_snapshot["response"] = dict(reversed(list(self.response.items())))
        self.assertEqual(self.decoded(reversed_snapshot), expected)


class GoeGeminiV4Decoder(unittest.TestCase):
    def setUp(self):
        self.raw = json.loads(GEMINI_V4_FIXTURE.read_text())
        self.response = self.raw["response"]

    def test_gemini_v4_59_4_fixture_normalizes_only_documented_subset(self):
        decoded = decode_snapshot(self.raw)
        self.assertEqual(decoded["model"], "go-e Charger Gemini (V4)")
        self.assertEqual(decoded["firmware"], "59.4")
        self.assertEqual(decoded["variant"],
                         {"nominal_power_kw": 22, "max_current_a": 32})
        observations = decoded["observations"]
        self.assertEqual(observations["total_energy"],
                         {"quality": "available", "value": 654321, "unit": "Wh"})
        self.assertEqual(observations["since_connection_energy"],
                         {"quality": "available", "value": 789.25, "unit": "Wh"})
        self.assertEqual(observations["grid_power"],
                         {"quality": "available", "value": 800.0, "unit": "W"})
        self.assertEqual(observations["pv_power"],
                         {"quality": "available", "value": 0.0, "unit": "W"})
        self.assertEqual(observations["battery_power"],
                         {"quality": "unavailable", "value": None, "unit": "W"})
        self.assertEqual(observations["cable_current_limit"],
                         {"quality": "available", "value": 22, "unit": "A"})
        self.assertEqual(observations["allowed_charge_current"],
                         {"quality": "unavailable", "value": None, "unit": "A"})
        self.assertEqual(observations["charge_permission"],
                         {"quality": "available", "value": False})
        self.assertEqual(observations["adapter_16a_used"],
                         {"quality": "available", "value": True})
        self.assertEqual(observations["charger_reported_car_state"],
                         {"quality": "available", "value": "idle", "code": 1})

    def test_gemini_v4_rejects_other_firmware_and_unverified_model_labels(self):
        for firmware in ("59.3", "60.2", "60.3", "60.4", "latest"):
            snapshot = copy.deepcopy(self.raw)
            snapshot["response"]["fwv"] = firmware
            with self.subTest(firmware=firmware), self.assertRaises(ValueError):
                decode_snapshot(snapshot)
        for model in ("go-eCharger_V4", "Gemini", "go-e Charger Gemini",
                      "go-e Charger Gemini flex (V4)",
                      "go-e Charger Gemini 2.0 (V5)", "go-eCharger_V5"):
            snapshot = copy.deepcopy(self.raw)
            snapshot["model"] = model
            with self.subTest(model=model), self.assertRaises(ValueError):
                decode_snapshot(snapshot)

    def test_ocpp_model_value_does_not_define_local_typ_or_broaden_fields(self):
        self.response.update({
            "typ": "go-eCharger_V4",
            "nrg": [230.0] * 16,
            "err": 0,
        })
        decoded = decode_snapshot(self.raw)
        self.assertEqual(decoded["model"], "go-e Charger Gemini (V4)")
        encoded = json.dumps(decoded)
        for key in ("typ", "nrg", "err", "go-eCharger_V4"):
            self.assertNotIn(key, encoded)
        self.assertNotIn("charger_total_power", decoded["observations"])
        self.assertNotIn("charger_error", decoded["observations"])

    def test_gemini_v4_retains_59_4_unknown_null_and_missing_semantics(self):
        self.response["car"] = 6
        self.assertEqual(decode_snapshot(self.raw)["observations"]
                         ["charger_reported_car_state"],
                         {"quality": "unknown", "value": None, "code": 6})
        self.response["car"] = None
        self.assertEqual(decode_snapshot(self.raw)["observations"]
                         ["charger_reported_car_state"],
                         {"quality": "unavailable", "value": None})
        self.response.pop("car")
        self.assertEqual(decode_snapshot(self.raw)["observations"]
                         ["charger_reported_car_state"],
                         {"quality": "missing", "value": None})
        self.response.pop("cbl")
        self.assertEqual(decode_snapshot(self.raw)["observations"]
                         ["cable_current_limit"],
                         {"quality": "missing", "value": None, "unit": "A"})


class GoeFileAdmission(unittest.TestCase):
    def test_exact_file_bound_and_oversize(self):
        content = FIXTURE.read_bytes()
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "snapshot.json"
            path.write_bytes(content + b" " * (MAX_FIXTURE_BYTES - len(content)))
            self.assertEqual(path.stat().st_size, MAX_FIXTURE_BYTES)
            self.assertEqual(load_goe_snapshot(path), load_goe_snapshot(FIXTURE))
            path.write_bytes(content + b" " * (MAX_FIXTURE_BYTES + 1 - len(content)))
            with self.assertRaisesRegex(ValueError, "^invalid go-e snapshot$"):
                load_goe_snapshot(path)

    def test_duplicate_nonfinite_and_non_utf8_rejected(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "bad.json"
            path.write_text(FIXTURE.read_text().replace(
                '"fwv": "60.4"', '"fwv": "60.4", "fwv": "60.4"'))
            with self.assertRaisesRegex(ValueError, "^duplicate JSON field$"):
                load_goe_snapshot(path)
            path.write_text(FIXTURE.read_text().replace('"ppv": 4200.0', '"ppv": NaN'))
            with self.assertRaisesRegex(ValueError, "^invalid nonfinite JSON number$"):
                load_goe_snapshot(path)
            path.write_bytes(FIXTURE.read_text().encode("utf-16"))
            with self.assertRaises(UnicodeError):
                load_goe_snapshot(path)

    def test_actual_read_is_bounded_before_decode(self):
        class Reader:
            def __init__(self):
                self.limits = []
                self.reads = 0
            def __enter__(self):
                return self
            def __exit__(self, *args):
                return False
            def read(self, limit):
                self.limits.append(limit)
                self.reads += 1
                return b"not-json"

        reader = Reader()
        fake_stat = SimpleNamespace(st_mode=stat.S_IFREG, st_size=1)
        with mock.patch("reconcile.os.open", return_value=123), \
             mock.patch("reconcile.os.fstat", return_value=fake_stat), \
             mock.patch("reconcile.os.fdopen", return_value=reader):
            with self.assertRaises(ValueError):
                load_goe_snapshot(Path("synthetic.json"))
        self.assertEqual(reader.limits, [MAX_FIXTURE_BYTES + 1])
        self.assertEqual(reader.reads, 1)

    def test_nonregular_input_rejected_without_blocking_read(self):
        assert_fifo_rejected(self, load_goe_snapshot, "invalid go-e snapshot", "go-e")

    def test_deep_input_rejected_before_json_without_raw_echo(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "deep.json"
            path.write_bytes(b"[" * 65 + b'"DO-NOT-EXPOSE"' + b"]" * 65)
            with mock.patch("reconcile.json.loads",
                            side_effect=AssertionError("JSON parser called")):
                with self.assertRaisesRegex(ValueError, "^invalid go-e snapshot$") \
                        as caught:
                    load_goe_snapshot(path)
            self.assertNotIn("DO-NOT-EXPOSE", str(caught.exception))


class GoeWire(unittest.TestCase):
    def requests(self):
        return [
            {"jsonrpc": "2.0", "id": 1, "method": "initialize",
             "params": {"protocolVersion": "2025-11-25"}},
            {"jsonrpc": "2.0", "method": "notifications/initialized"},
            {"jsonrpc": "2.0", "id": 2, "method": "tools/list"},
            {"jsonrpc": "2.0", "id": 3, "method": "tools/call",
             "params": {"name": "goe_observations", "arguments": {}}},
            {"jsonrpc": "2.0", "id": 4, "method": "tools/call",
             "params": {"name": "goe_observations", "arguments": {"amp": 32}}},
            {"jsonrpc": "2.0", "id": 5, "method": "tools/call",
             "params": {"name": "goe_set_state", "arguments": {}}},
        ]

    def run_wire(self, extra):
        proc = run_program(
            [sys.executable, str(ROOT / "mcp_reference.py"), "--config", str(CONFIG)] + extra,
            input="\n".join(map(json.dumps, self.requests())) + "\n",
            text=True, capture_output=True, check=True, timeout=5)
        self.assertEqual(proc.stderr, "")
        return [json.loads(line) for line in proc.stdout.splitlines()]

    def test_optional_read_only_tool_and_no_write_path(self):
        replies = self.run_wire([])
        names = [tool["name"] for tool in replies[1]["result"]["tools"]]
        self.assertNotIn("goe_observations", names)
        self.assertIn("error", replies[2])
        replies = self.run_wire(["--goe-snapshot", str(FIXTURE)])
        tools = {tool["name"]: tool for tool in replies[1]["result"]["tools"]}
        self.assertEqual(set(tools), {"reconcile_preview", "desired_state", "goe_observations"})
        self.assertTrue(tools["goe_observations"]["annotations"]["readOnlyHint"])
        self.assertFalse(tools["goe_observations"]["annotations"]["destructiveHint"])
        self.assertEqual(replies[2]["result"]["structuredContent"], load_goe_snapshot(FIXTURE))
        self.assertEqual(json.loads(replies[2]["result"]["content"][0]["text"]),
                         load_goe_snapshot(FIXTURE))
        self.assertIn("error", replies[3])
        self.assertIn("error", replies[4])

    def test_gemini_v4_fixture_uses_same_read_only_tool(self):
        replies = self.run_wire(["--goe-snapshot", str(GEMINI_V4_FIXTURE)])
        tool = next(tool for tool in replies[1]["result"]["tools"]
                    if tool["name"] == "goe_observations")
        self.assertTrue(tool["annotations"]["readOnlyHint"])
        self.assertFalse(tool["annotations"]["destructiveHint"])
        data = replies[2]["result"]["structuredContent"]
        self.assertEqual(data, load_goe_snapshot(GEMINI_V4_FIXTURE))
        self.assertEqual(data["model"], "go-e Charger Gemini (V4)")
        self.assertEqual(data["firmware"], "59.4")
        self.assertIn("error", replies[3])
        self.assertIn("error", replies[4])

    def test_invalid_snapshot_stops_before_service(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "bad.json"
            path.write_text("{}")
            proc = run_program(
                [sys.executable, str(ROOT / "mcp_reference.py"), "--config", str(CONFIG),
                 "--goe-snapshot", str(path)], input="", text=True,
                capture_output=True, timeout=5)
            self.assertEqual(proc.returncode, 2)
            self.assertEqual(proc.stdout, "")
            self.assertEqual(proc.stderr,
                             "cave-smart-home: invalid or unreadable configuration\n")


if __name__ == "__main__":
    unittest.main()
