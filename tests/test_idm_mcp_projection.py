"""Bounded synthetic IDM read-only MCP projection and fail-closed tests."""
import copy
import json
import os
from pathlib import Path
import stat
import subprocess
import sys
import tempfile
import threading
from types import SimpleNamespace
import unittest
from unittest import mock

from idm_reference import MAX_FIXTURE_BYTES, load_idm_snapshot, project_snapshot

ROOT = Path(__file__).resolve().parents[1]
FIXTURE = ROOT / "examples/idm-snapshot.synthetic.json"
CONFIG = ROOT / "examples/synthetic.json"
PYTHON = [sys.executable] + (["-O"] if sys.flags.optimize else [])


def snapshot():
    return json.loads(FIXTURE.read_text())


def expected(quality="fresh", value="3.25"):
    return {
        "schema_version": 1,
        "source": "idm-navigator-4122-simulation",
        "synthetic": True,
        "source_revision": "812584_Rev.11",
        "captured_s": 100,
        "as_of_s": 105,
        "ttl_s": 10,
        "observation": {
            "quality": quality,
            "value": value,
            "unit": "kW",
            "address": 4122,
            "type": "FLOAT",
            "access": "RO",
        },
    }


def requests():
    return [
        {"jsonrpc": "2.0", "id": 1, "method": "initialize",
         "params": {"protocolVersion": "2025-11-25"}},
        {"jsonrpc": "2.0", "method": "notifications/initialized"},
        {"jsonrpc": "2.0", "id": 2, "method": "tools/list"},
        {"jsonrpc": "2.0", "id": 3, "method": "tools/call",
         "params": {"name": "idm_observations", "arguments": {}}},
        {"jsonrpc": "2.0", "id": 4, "method": "tools/call",
         "params": {"name": "idm_observations", "arguments": {"power": 0}}},
        {"jsonrpc": "2.0", "id": 5, "method": "tools/call",
         "params": {"name": "idm_set_state", "arguments": {}}},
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


class IdmProjection(unittest.TestCase):
    def test_exact_fresh_projection_and_input_immutability(self):
        raw = snapshot()
        original = copy.deepcopy(raw)
        self.assertEqual(project_snapshot(raw), expected())
        self.assertEqual(raw, original)
        encoded = json.dumps(project_snapshot(raw))
        self.assertNotIn("3.2500", encoded)
        self.assertNotIn('"field"', encoded)
        self.assertNotIn('"state"', encoded)

    def test_all_nonfresh_qualities_suppress_value_without_inference(self):
        stale = snapshot()
        stale["as_of_s"] = 110
        missing_field = snapshot()
        missing_field["field"] = None
        missing_value = snapshot()
        del missing_value["field"]["value"]
        invalid = snapshot()
        invalid["field"]["value"] = "PRIVATE-MALFORMED"
        unsupported_source = snapshot()
        unsupported_source["field"]["address"] = 9999
        unsupported_value = snapshot()
        unsupported_value["field"]["value"] = 1.5
        cases = (
            (stale, "stale"),
            (missing_field, "unavailable"),
            (missing_value, "unavailable"),
            (invalid, "unavailable"),
            (unsupported_source, "unsupported"),
            (unsupported_value, "unsupported"),
        )
        for raw, quality in cases:
            with self.subTest(quality=quality, raw=raw):
                projected = project_snapshot(raw)
                self.assertEqual(projected["observation"],
                                 expected(quality, None)["observation"])
                self.assertNotIn("PRIVATE-MALFORMED", json.dumps(projected))
                self.assertNotIn("state", projected["observation"])

    def test_malformed_envelope_fails_closed_with_adapter_error(self):
        wrong_schema = snapshot()
        wrong_schema["schema_version"] = 2
        not_synthetic = snapshot()
        not_synthetic["synthetic"] = False
        expired_ttl = snapshot()
        expired_ttl["ttl_s"] = 0
        extra = snapshot()
        extra["private"] = "DO-NOT-EXPOSE"
        for raw in (None, [], {}, wrong_schema, not_synthetic, expired_ttl, extra):
            with self.subTest(raw=raw):
                with self.assertRaisesRegex(ValueError, "^invalid IDM snapshot$"):
                    project_snapshot(raw)


class IdmFileAdmission(unittest.TestCase):
    def test_regular_file_exact_bound_and_strict_json(self):
        content = FIXTURE.read_bytes()
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "snapshot.json"
            path.write_bytes(content + b" " * (MAX_FIXTURE_BYTES - len(content)))
            self.assertEqual(path.stat().st_size, MAX_FIXTURE_BYTES)
            self.assertEqual(load_idm_snapshot(path), expected())
            path.write_bytes(content + b" " * (MAX_FIXTURE_BYTES + 1 - len(content)))
            with self.assertRaisesRegex(
                    ValueError, "^configuration exceeds 524288-byte size bound$"):
                load_idm_snapshot(path)
            path.write_text(FIXTURE.read_text().replace(
                '"ttl_s": 10', '"ttl_s": 10, "ttl_s": 10'))
            with self.assertRaisesRegex(ValueError, "^duplicate JSON field$"):
                load_idm_snapshot(path)
            path.write_text(FIXTURE.read_text().replace('"3.2500"', 'NaN'))
            with self.assertRaisesRegex(ValueError, "^invalid nonfinite JSON number$"):
                load_idm_snapshot(path)
            path.write_bytes(FIXTURE.read_text().encode("utf-16"))
            with self.assertRaises(UnicodeError):
                load_idm_snapshot(path)
            path.write_text('{"private":"DO-NOT-EXPOSE"')
            with self.assertRaises(ValueError) as caught:
                load_idm_snapshot(path)
            self.assertNotIn("DO-NOT-EXPOSE", str(caught.exception))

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
                load_idm_snapshot(Path("synthetic.json"))
        self.assertEqual(reader.limits, [MAX_FIXTURE_BYTES + 1])
        self.assertEqual(reader.reads, 1)

    def test_nonregular_input_rejected_without_blocking_read(self):
        with tempfile.TemporaryDirectory() as tmp:
            fifo = Path(tmp) / "snapshot.fifo"
            os.mkfifo(fifo)
            outcome = []

            def call():
                try:
                    load_idm_snapshot(fifo)
                except ValueError as error:
                    outcome.append(error)

            thread = threading.Thread(target=call, daemon=True)
            thread.start()
            thread.join(5)
            self.assertFalse(thread.is_alive(), "IDM admission blocked on FIFO")
        self.assertEqual(len(outcome), 1)
        self.assertEqual(str(outcome[0]), "configuration is not a regular file")

    def test_nesting_beyond_limit_rejected_before_json(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "deep.json"
            path.write_bytes(b"[" * 65 + b"]" * 65)
            with self.assertRaisesRegex(
                    ValueError, "^configuration exceeds nesting bound$"):
                load_idm_snapshot(path)


class IdmWire(unittest.TestCase):
    def test_optional_read_only_tool_exact_output_and_no_side_effects(self):
        without = run_wire([])
        base_names = {tool["name"] for tool in without[1]["result"]["tools"]}
        self.assertEqual(base_names, {"reconcile_preview", "desired_state"})
        self.assertEqual(without[2]["error"]["code"], -32601)

        with_idm = run_wire(["--idm-snapshot", str(FIXTURE)])
        tools = {tool["name"]: tool for tool in with_idm[1]["result"]["tools"]}
        self.assertEqual(set(tools), base_names | {"idm_observations"})
        tool = tools["idm_observations"]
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
        self.assertEqual(with_idm[2]["result"]["structuredContent"], expected())
        self.assertEqual(json.loads(with_idm[2]["result"]["content"][0]["text"]),
                         expected())
        self.assertEqual(with_idm[3]["error"]["code"], -32602)
        self.assertEqual(with_idm[4]["error"]["code"], -32601)
        self.assertEqual(with_idm[5]["result"]["content"][0]["text"],
                         without[5]["result"]["content"][0]["text"])

    def test_wire_stale_missing_invalid_and_unsupported_fail_closed(self):
        stale = snapshot()
        stale["as_of_s"] = 110
        missing = snapshot()
        missing["field"] = None
        invalid = snapshot()
        invalid["field"]["value"] = "PRIVATE-MALFORMED"
        unsupported = snapshot()
        unsupported["field"]["address"] = 9999
        with tempfile.TemporaryDirectory() as tmp:
            for name, raw, quality in (
                    ("stale", stale, "stale"),
                    ("missing", missing, "unavailable"),
                    ("invalid", invalid, "unavailable"),
                    ("unsupported", unsupported, "unsupported")):
                path = Path(tmp) / (name + ".json")
                path.write_text(json.dumps(raw))
                with self.subTest(quality=quality):
                    replies = run_wire(["--idm-snapshot", str(path)])
                    projected = replies[2]["result"]["structuredContent"]
                    self.assertEqual(projected["observation"],
                                     expected(quality, None)["observation"])
                    self.assertNotIn("PRIVATE-MALFORMED", json.dumps(replies))

    def test_invalid_admission_stops_before_service_without_raw_echo(self):
        payloads = (
            ("malformed", b'{"private":"DO-NOT-EXPOSE"'),
            ("oversize", b'"' + b"x" * (MAX_FIXTURE_BYTES + 1) + b'"'),
            ("deep", b"[" * 65 + b'"DO-NOT-EXPOSE"' + b"]" * 65),
            ("duplicate", b'{"schema_version":1,"schema_version":1,'
                          b'"private":"DO-NOT-EXPOSE"}'),
            ("invalid_utf8", b'\xffDO-NOT-EXPOSE'),
        )
        with tempfile.TemporaryDirectory() as tmp:
            for name, payload in payloads:
                path = Path(tmp) / (name + ".json")
                path.write_bytes(payload)
                with self.subTest(name=name):
                    proc = subprocess.run(
                        PYTHON + [str(ROOT / "mcp_reference.py"),
                                  "--config", str(CONFIG),
                                  "--idm-snapshot", str(path)],
                        input="", text=True, capture_output=True, timeout=5)
                    self.assertEqual(proc.returncode, 2)
                    self.assertEqual(proc.stdout, "")
                    self.assertEqual(
                        proc.stderr,
                        "cave-smart-home: invalid or unreadable configuration\n")
                    self.assertNotIn("DO-NOT-EXPOSE", proc.stdout + proc.stderr)
                    self.assertNotIn("x" * 32, proc.stdout + proc.stderr)


if __name__ == "__main__":
    unittest.main()
