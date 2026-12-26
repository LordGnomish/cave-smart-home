"""Bounded synthetic Zehnder read-only MCP projection and fail-closed tests."""
import copy
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import threading
import unittest

from zehnder_reference import (
    MAX_FIXTURE_BYTES,
    load_zehnder_snapshot,
    project_snapshot,
)

ROOT = Path(__file__).resolve().parents[1]
FIXTURE = ROOT / "examples/zehnder-snapshot.synthetic.json"
CONFIG = ROOT / "examples/synthetic.json"
PYTHON = [sys.executable] + (["-O"] if sys.flags.optimize else [])


def snapshot():
    return json.loads(FIXTURE.read_text())


def expected_filter_days(quality="fresh", value=30):
    return {
        "quality": quality,
        "value": value,
        "gateway": "ComfoConnect PRO",
        "device_family": "ComfoAirQ/Flex",
        "table": "input registers",
        "address": 0x001A,
        "name": "Filter days remaining",
        "access": "R",
        "type": "ushort",
        "unit": "days",
        "note": "warning",
    }


def expected_filter_dirty(quality="fresh", value=False):
    return {
        "quality": quality,
        "value": value,
        "gateway": "ComfoConnect PRO",
        "device_family": "ComfoAirQ/Flex",
        "table": "discrete inputs",
        "address": 0x0004,
        "name": "Filter dirty",
        "access": "R",
        "type": "bool",
        "unit": None,
        "note": "alarm",
    }


def expected_outdoor_temperature(quality="fresh", value=-155):
    return {
        "quality": quality,
        "value": value,
        "gateway": "ComfoConnect PRO",
        "device_family": "ComfoAirQ/Flex",
        "table": "input registers",
        "address": 0x000B,
        "name": "Outdoor temperature",
        "access": "R",
        "type": "short",
        "unit": "°C*10",
        "scale": "0.1°C",
    }


def expected_supply_temperature(quality="fresh", value=205):
    return {
        "quality": quality,
        "value": value,
        "gateway": "ComfoConnect PRO",
        "device_family": "ComfoAirQ/Flex",
        "table": "input registers",
        "address": 0x000C,
        "name": "Supply temperature",
        "access": "R",
        "type": "short",
        "unit": "°C*10",
        "scale": "0.1°C",
    }


def expected(quality="fresh", value=450):
    return {
        "schema_version": 1,
        "source": "zehnder-comfoairq-co2-zone1-simulation",
        "synthetic": True,
        "source_revision": "Zehnder Installer Manual_REV00-08-2025",
        "interface_revision": 137,
        "captured_s": 100,
        "as_of_s": 105,
        "ttl_s": 10,
        "observation": {
            "quality": quality,
            "value": value,
            "gateway": "ComfoConnect PRO",
            "device_family": "ComfoAirQ/Flex",
            "table": "input registers",
            "address": 0x0012,
            "name": "CO2 sensor zone 1",
            "access": "R",
            "type": "ushort",
            "unit": "ppm",
        },
        "filter_days_remaining": expected_filter_days(),
        "filter_dirty": expected_filter_dirty(),
        "outdoor_temperature": expected_outdoor_temperature(),
        "supply_temperature": expected_supply_temperature(),
    }


def requests():
    return [
        {"jsonrpc": "2.0", "id": 1, "method": "initialize",
         "params": {"protocolVersion": "2025-11-25"}},
        {"jsonrpc": "2.0", "method": "notifications/initialized"},
        {"jsonrpc": "2.0", "id": 2, "method": "tools/list"},
        {"jsonrpc": "2.0", "id": 3, "method": "tools/call",
         "params": {"name": "zehnder_observations", "arguments": {}}},
        {"jsonrpc": "2.0", "id": 4, "method": "tools/call",
         "params": {"name": "zehnder_observations", "arguments": {"value": 0}}},
        {"jsonrpc": "2.0", "id": 5, "method": "tools/call",
         "params": {"name": "zehnder_set_state", "arguments": {}}},
        {"jsonrpc": "2.0", "id": 6, "method": "tools/call",
         "params": {"name": "reconcile_preview", "arguments": {}}},
    ]


def run_wire(extra):
    proc = subprocess.run(
        PYTHON + [str(ROOT / "mcp_reference.py"), "--config", str(CONFIG)] + extra,
        input="\n".join(map(json.dumps, requests())) + "\n",
        text=True, capture_output=True, check=True, timeout=5)
    if proc.stderr:
        raise AssertionError(proc.stderr)
    return [json.loads(line) for line in proc.stdout.splitlines()]


class ZehnderProjection(unittest.TestCase):
    def test_exact_fresh_projection_and_input_immutability(self):
        raw = snapshot()
        original = copy.deepcopy(raw)
        self.assertEqual(project_snapshot(raw), expected())
        self.assertEqual(raw, original)
        encoded = json.dumps(project_snapshot(raw))
        self.assertNotIn('"field"', encoded)
        self.assertNotIn('"state"', encoded)
        self.assertNotIn("air_quality", encoded)

    def test_nonfresh_qualities_suppress_value_without_inference(self):
        stale = snapshot()
        stale["as_of_s"] = 110
        missing = snapshot()
        missing["field"] = None
        invalid = snapshot()
        invalid["field"]["value"] = -1
        unsupported_source = snapshot()
        unsupported_source["field"]["address"] = 0x0013
        unsupported_value = snapshot()
        unsupported_value["field"]["value"] = 450.0
        for raw, quality in (
                (stale, "stale"),
                (missing, "unavailable"),
                (invalid, "unavailable"),
                (unsupported_source, "unsupported"),
                (unsupported_value, "unsupported")):
            with self.subTest(quality=quality, raw=raw):
                projected = project_snapshot(raw)
                self.assertEqual(projected["observation"],
                                 expected(quality, None)["observation"])
                self.assertNotIn("air_quality", projected["observation"])

    def test_filter_projection_absence_stale_and_unsupported_without_inference(self):
        absent = snapshot()
        del absent["filter_days_remaining"]
        del absent["filter_dirty"]
        stale = snapshot()
        stale["as_of_s"] = 110
        unsupported = snapshot()
        unsupported["filter_days_remaining"]["address"] = 0x0004
        unsupported["filter_dirty"]["address"] = 0x001A
        invalid = snapshot()
        invalid["filter_days_remaining"]["value"] = -1
        invalid["filter_dirty"]["value"] = 0
        for name, raw, days_quality, dirty_quality in (
                ("absent", absent, "unavailable", "unavailable"),
                ("stale", stale, "stale", "stale"),
                ("unsupported", unsupported, "unsupported", "unsupported"),
                ("invalid", invalid, "unavailable", "unsupported")):
            with self.subTest(name=name):
                projected = project_snapshot(raw)
                self.assertEqual(projected["filter_days_remaining"],
                                 expected_filter_days(days_quality, None))
                self.assertEqual(projected["filter_dirty"],
                                 expected_filter_dirty(dirty_quality, None))
                encoded = json.dumps(projected)
                self.assertNotIn("reset", encoded)
                self.assertNotIn("expiry", encoded)
                self.assertNotIn("measured_dirt", encoded)

    def test_temperature_projection_absence_stale_and_invalid(self):
        absent = snapshot()
        del absent["outdoor_temperature"]
        del absent["supply_temperature"]
        stale = snapshot()
        stale["as_of_s"] = 110
        unsupported = snapshot()
        unsupported["outdoor_temperature"]["address"] = 0x000C
        unsupported["supply_temperature"]["value"] = 205.0
        invalid = snapshot()
        invalid["outdoor_temperature"]["value"] = -32769
        invalid["supply_temperature"]["value"] = 32768
        for name, raw, outdoor_quality, supply_quality in (
                ("absent", absent, "unavailable", "unavailable"),
                ("stale", stale, "stale", "stale"),
                ("unsupported", unsupported, "unsupported", "unsupported"),
                ("invalid", invalid, "unavailable", "unavailable")):
            with self.subTest(name=name):
                projected = project_snapshot(raw)
                self.assertEqual(projected["outdoor_temperature"],
                                 expected_outdoor_temperature(outdoor_quality, None))
                self.assertEqual(projected["supply_temperature"],
                                 expected_supply_temperature(supply_quality, None))
                self.assertNotIn("heat_recovery_efficiency", projected)
                self.assertNotIn("airflow", projected)

    def test_malformed_envelope_fails_closed_with_adapter_error(self):
        wrong_schema = snapshot()
        wrong_schema["schema_version"] = 2
        not_synthetic = snapshot()
        not_synthetic["synthetic"] = False
        zero_ttl = snapshot()
        zero_ttl["ttl_s"] = 0
        extra = snapshot()
        extra["private"] = "DO-NOT-EXPOSE"
        for raw in (None, [], {}, wrong_schema, not_synthetic, zero_ttl, extra):
            with self.subTest(raw=raw):
                with self.assertRaisesRegex(ValueError, "^invalid Zehnder snapshot$"):
                    project_snapshot(raw)


class ZehnderFileAdmission(unittest.TestCase):
    def test_regular_file_exact_bound_and_strict_json(self):
        content = FIXTURE.read_bytes()
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "snapshot.json"
            path.write_bytes(content + b" " * (MAX_FIXTURE_BYTES - len(content)))
            self.assertEqual(path.stat().st_size, MAX_FIXTURE_BYTES)
            self.assertEqual(load_zehnder_snapshot(path), expected())
            path.write_bytes(content + b" " * (MAX_FIXTURE_BYTES + 1 - len(content)))
            with self.assertRaisesRegex(
                    ValueError, "^configuration exceeds 524288-byte size bound$"):
                load_zehnder_snapshot(path)
            path.write_text(FIXTURE.read_text().replace(
                '"ttl_s": 10', '"ttl_s": 10, "ttl_s": 10'))
            with self.assertRaisesRegex(ValueError, "^duplicate JSON field$"):
                load_zehnder_snapshot(path)
            path.write_text(FIXTURE.read_text().replace('"value": 450', '"value": NaN'))
            with self.assertRaisesRegex(ValueError, "^invalid nonfinite JSON number$"):
                load_zehnder_snapshot(path)
            path.write_bytes(FIXTURE.read_text().encode("utf-16"))
            with self.assertRaises(UnicodeError):
                load_zehnder_snapshot(path)
            path.write_text('{"private":"DO-NOT-EXPOSE"')
            with self.assertRaises(ValueError) as caught:
                load_zehnder_snapshot(path)
            self.assertNotIn("DO-NOT-EXPOSE", str(caught.exception))

    def test_nonregular_input_rejected_without_blocking_read(self):
        with tempfile.TemporaryDirectory() as tmp:
            fifo = Path(tmp) / "snapshot.fifo"
            os.mkfifo(fifo)
            outcome = []

            def call():
                try:
                    load_zehnder_snapshot(fifo)
                except ValueError as error:
                    outcome.append(error)

            thread = threading.Thread(target=call, daemon=True)
            thread.start()
            thread.join(5)
            self.assertFalse(thread.is_alive(), "Zehnder admission blocked on FIFO")
        self.assertEqual(len(outcome), 1)
        self.assertEqual(str(outcome[0]), "configuration is not a regular file")

    def test_nesting_beyond_limit_rejected_before_json(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "deep.json"
            path.write_bytes(b"[" * 65 + b"]" * 65)
            with self.assertRaisesRegex(
                    ValueError, "^configuration exceeds nesting bound$"):
                load_zehnder_snapshot(path)


class ZehnderWire(unittest.TestCase):
    def test_optional_read_only_tool_exact_output_and_no_side_effects(self):
        without = run_wire([])
        base_names = {tool["name"] for tool in without[1]["result"]["tools"]}
        self.assertEqual(base_names, {"reconcile_preview", "desired_state"})
        self.assertEqual(without[2]["error"]["code"], -32601)

        with_zehnder = run_wire(["--zehnder-snapshot", str(FIXTURE)])
        tools = {tool["name"]: tool for tool in with_zehnder[1]["result"]["tools"]}
        self.assertEqual(set(tools), base_names | {"zehnder_observations"})
        tool = tools["zehnder_observations"]
        self.assertEqual(tool["inputSchema"],
                         {"type": "object", "properties": {}, "additionalProperties": False})
        self.assertEqual(tool["annotations"], {
            "readOnlyHint": True,
            "destructiveHint": False,
            "idempotentHint": True,
            "openWorldHint": False,
        })
        self.assertFalse(any(any(word in name.lower() for word in
                                 ("set", "write", "commit", "apply", "delete"))
                             for name in tools))
        self.assertEqual(with_zehnder[2]["result"]["structuredContent"], expected())
        self.assertEqual(json.loads(with_zehnder[2]["result"]["content"][0]["text"]),
                         expected())
        self.assertEqual(with_zehnder[3]["error"]["code"], -32602)
        self.assertEqual(with_zehnder[4]["error"]["code"], -32601)
        self.assertEqual(with_zehnder[5]["result"]["content"][0]["text"],
                         without[5]["result"]["content"][0]["text"])

    def test_wire_stale_and_unsupported_suppress_value(self):
        stale = snapshot()
        stale["as_of_s"] = 110
        unsupported = snapshot()
        unsupported["field"]["address"] = 0x0013
        with tempfile.TemporaryDirectory() as tmp:
            for name, raw, quality in (
                    ("stale", stale, "stale"),
                    ("unsupported", unsupported, "unsupported")):
                path = Path(tmp) / (name + ".json")
                path.write_text(json.dumps(raw))
                with self.subTest(quality=quality):
                    replies = run_wire(["--zehnder-snapshot", str(path)])
                    projected = replies[2]["result"]["structuredContent"]
                    self.assertEqual(projected["observation"],
                                     expected(quality, None)["observation"])

    def test_wire_optional_filter_absence_is_unavailable_without_new_tool(self):
        raw = snapshot()
        del raw["filter_days_remaining"]
        del raw["filter_dirty"]
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "absent.json"
            path.write_text(json.dumps(raw))
            replies = run_wire(["--zehnder-snapshot", str(path)])
        tools = {tool["name"] for tool in replies[1]["result"]["tools"]}
        self.assertEqual(tools, {"reconcile_preview", "desired_state", "zehnder_observations"})
        projected = replies[2]["result"]["structuredContent"]
        self.assertEqual(projected["observation"], expected()["observation"])
        self.assertEqual(projected["filter_days_remaining"],
                         expected_filter_days("unavailable", None))
        self.assertEqual(projected["filter_dirty"],
                         expected_filter_dirty("unavailable", None))
        self.assertEqual(replies[5]["result"]["content"][0]["text"],
                         run_wire([])[5]["result"]["content"][0]["text"])

    def test_wire_optional_temperature_absence_is_unavailable_without_new_tool(self):
        raw = snapshot()
        del raw["outdoor_temperature"]
        del raw["supply_temperature"]
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "absent-temperature.json"
            path.write_text(json.dumps(raw))
            replies = run_wire(["--zehnder-snapshot", str(path)])
        tools = {tool["name"] for tool in replies[1]["result"]["tools"]}
        self.assertEqual(tools, {"reconcile_preview", "desired_state", "zehnder_observations"})
        projected = replies[2]["result"]["structuredContent"]
        self.assertEqual(projected["outdoor_temperature"],
                         expected_outdoor_temperature("unavailable", None))
        self.assertEqual(projected["supply_temperature"],
                         expected_supply_temperature("unavailable", None))
        self.assertEqual(projected["filter_days_remaining"], expected_filter_days())
        self.assertEqual(projected["filter_dirty"], expected_filter_dirty())
        self.assertEqual(replies[5]["result"]["content"][0]["text"],
                         run_wire([])[5]["result"]["content"][0]["text"])

    def test_malformed_snapshot_stops_before_service_without_raw_echo(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "bad.json"
            path.write_text('{"private":"DO-NOT-EXPOSE"')
            proc = subprocess.run(
                PYTHON + [str(ROOT / "mcp_reference.py"), "--config", str(CONFIG),
                          "--zehnder-snapshot", str(path)],
                input="", text=True, capture_output=True, timeout=5)
            self.assertEqual(proc.returncode, 2)
            self.assertEqual(proc.stdout, "")
            self.assertEqual(proc.stderr,
                             "cave-smart-home: invalid or unreadable configuration\n")
            self.assertNotIn("DO-NOT-EXPOSE", proc.stdout + proc.stderr)


if __name__ == "__main__":
    unittest.main()
