import json
import os
import stat
import sys
import tempfile
import threading
import unittest
from pathlib import Path
from types import SimpleNamespace
from unittest import mock

from security.run_program import run_program
from reconcile import MAX_CONFIG_BYTES, MAX_RESOURCES, load_config, load_fixture, plan

ROOT = Path(__file__).resolve().parents[1]
SIZE_MESSAGE = "configuration exceeds 1048576-byte size bound"
COUNT_MESSAGE = "configuration exceeds 1024-resource bound"
NOT_REGULAR_MESSAGE = "configuration is not a regular file"


def synthetic_resource(i):
    return {
        "id": f"light.r{i}", "domain": "HA", "owner": "HA",
        "desired": "on", "observed": "on",
        "observed_s": 0, "ttl_s": 10, "revision": 0,
        "hold": False, "pending": False,
        "gates": {}, "gates_s": 0,
    }


def synthetic_config(count):
    return {
        "schema_version": 1, "generation": 0, "now_s": 0,
        "resources": [synthetic_resource(i) for i in range(count)],
    }


class SizeBound(unittest.TestCase):
    def write(self, tmp, payload):
        path = Path(tmp) / "config.json"
        path.write_bytes(payload if isinstance(payload, bytes) else payload.encode("utf-8"))
        return path

    def test_exact_size_limit_accepted(self):
        fixture = load_fixture()
        body = json.dumps(fixture)
        with tempfile.TemporaryDirectory() as tmp:
            path = self.write(tmp, body + " " * (MAX_CONFIG_BYTES - len(body.encode("utf-8"))))
            self.assertEqual(path.stat().st_size, MAX_CONFIG_BYTES)
            self.assertEqual(plan(load_config(path)), plan(fixture))

    def test_one_byte_over_size_limit_rejected_before_parse(self):
        # The extra byte also makes the JSON invalid; the size-bound message
        # proves the file is rejected from its size, before parsing.
        with tempfile.TemporaryDirectory() as tmp:
            path = self.write(tmp, b"{" + b" " * MAX_CONFIG_BYTES)
            with self.assertRaises(ValueError) as ctx:
                load_config(path)
            self.assertEqual(str(ctx.exception), SIZE_MESSAGE)

    def test_cli_rejects_oversized_config_without_echoing_data(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = self.write(tmp, b'"' + b"x" * MAX_CONFIG_BYTES + b'"')
            run = run_program(
                [sys.executable, str(ROOT / "reconcile.py"), "--config", str(path)],
                text=True, capture_output=True, timeout=5)
            self.assertEqual(run.returncode, 2)
            self.assertEqual(run.stdout, "")
            self.assertIn("invalid or unreadable configuration", run.stderr)
            self.assertNotIn("x" * 32, run.stderr)


class ResourceCountBound(unittest.TestCase):
    def write(self, tmp, config):
        path = Path(tmp) / "config.json"
        path.write_text(json.dumps(config))
        return path

    def test_exact_resource_limit_accepted(self):
        config = synthetic_config(MAX_RESOURCES)
        with tempfile.TemporaryDirectory() as tmp:
            decisions = plan(load_config(self.write(tmp, config)))
        self.assertEqual(len(decisions), MAX_RESOURCES)
        self.assertTrue(all(d["decision"] == "noop" for d in decisions))

    def test_one_resource_over_limit_rejected_with_deterministic_message(self):
        config = synthetic_config(MAX_RESOURCES + 1)
        with tempfile.TemporaryDirectory() as tmp:
            path = self.write(tmp, config)
            with self.assertRaises(ValueError) as ctx:
                load_config(path)
        self.assertEqual(str(ctx.exception), COUNT_MESSAGE)
        self.assertNotIn("light.r0", str(ctx.exception))

    def test_direct_plan_at_resource_limit_accepted(self):
        decisions = plan(synthetic_config(MAX_RESOURCES))
        self.assertEqual(len(decisions), MAX_RESOURCES)
        self.assertTrue(all(d["decision"] == "noop" for d in decisions))

    def test_direct_plan_over_resource_limit_rejected_with_same_message(self):
        with self.assertRaises(ValueError) as ctx:
            plan(synthetic_config(MAX_RESOURCES + 1))
        self.assertEqual(str(ctx.exception), COUNT_MESSAGE)

    def test_at_limit_count_still_validated_resource_by_resource(self):
        config = synthetic_config(MAX_RESOURCES)
        config["resources"][-1] = {"id": "window.bad", "gates": {}}
        with tempfile.TemporaryDirectory() as tmp:
            with self.assertRaisesRegex(ValueError, "invalid resource|unknown resource kind|invalid safety gates|ownership"):
                load_config(self.write(tmp, config))


class BoundedBinaryRead(unittest.TestCase):
    def test_single_bounded_read_rejects_before_decode(self):
        # Oversized payload that is also invalid JSON: the size-bound message
        # proves the bytes are rejected before UTF-8 decode or JSON parse.
        payload = b"{" + b" " * MAX_CONFIG_BYTES
        reader = FakeReader(payload)
        fake_stat = SimpleNamespace(st_mode=stat.S_IFREG, st_size=MAX_CONFIG_BYTES)
        with mock.patch("reconcile.os.open", return_value=123), \
             mock.patch("reconcile.os.fstat", return_value=fake_stat), \
             mock.patch("reconcile.os.fdopen", return_value=reader):
            with self.assertRaises(ValueError) as ctx:
                load_config(Path("synthetic.json"))
        self.assertEqual(str(ctx.exception), SIZE_MESSAGE)
        # Exactly one read, capped at MAX_CONFIG_BYTES + 1, no stat fallback:
        # the file "grew" past its reported size within the same open.
        self.assertEqual(reader.requested, [MAX_CONFIG_BYTES + 1])
        self.assertEqual(reader.reads, 1)

    def test_oversized_file_rejected_despite_small_reported_metadata(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "grown.json"
            path.write_bytes(b" " * (MAX_CONFIG_BYTES + 1))
            # Metadata claims a small file; the read bound must still reject.
            fake_stat = SimpleNamespace(st_mode=stat.S_IFREG, st_size=64)
            with mock.patch("reconcile.os.fstat", return_value=fake_stat):
                with self.assertRaises(ValueError) as ctx:
                    load_config(path)
        self.assertEqual(str(ctx.exception), SIZE_MESSAGE)

    def test_non_regular_input_rejected_without_blocking(self):
        with tempfile.TemporaryDirectory() as tmp:
            fifo = Path(tmp) / "config.fifo"
            os.mkfifo(fifo)
            outcome = []
            def call():
                try:
                    load_config(fifo)
                except ValueError as exc:
                    outcome.append(exc)
            thread = threading.Thread(target=call, daemon=True)
            thread.start()
            thread.join(5)
            self.assertFalse(thread.is_alive(), "load_config blocked on non-regular input")
        self.assertEqual(len(outcome), 1)
        self.assertEqual(str(outcome[0]), NOT_REGULAR_MESSAGE)


class FakeReader:
    """Minimal binary stream stand-in recording every read size."""

    def __init__(self, payload):
        self.payload = payload
        self.requested = []
        self.reads = 0

    def read(self, n=-1):
        self.requested.append(n)
        self.reads += 1
        return self.payload

    def __enter__(self):
        return self

    def __exit__(self, *exc):
        return False


class ExistingGuardsUnchanged(unittest.TestCase):
    def test_duplicate_json_field_still_rejected(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "duplicate.json"
            path.write_text('{"schema_version":1,"schema_version":1,"generation":1,"now_s":0,"resources":[]}')
            with self.assertRaisesRegex(ValueError, "duplicate JSON field"):
                load_config(path)

    def test_safety_ownership_still_enforced(self):
        fixture = load_fixture()
        fixture["resources"][0]["owner"] = "AI"
        fixture["resources"][0]["hold"] = True
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "ownership.json"
            path.write_text(json.dumps(fixture))
            with self.assertRaisesRegex(ValueError, "invalid resource schema or ownership"):
                load_config(path)


if __name__ == "__main__":
    unittest.main()
