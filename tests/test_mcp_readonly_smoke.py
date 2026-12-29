"""Test-only, model-neutral read-only MCP protocol smoke slice on 331e7f67.

Scope pinned by Dot on PR #1: initialize / tools/list / read-only tools/call
with no write path, malformed input handling and line payload size bounds.
Production code is unchanged.
"""
import json
from pathlib import Path
import sys
import unittest

from security.run_program import run_program

ROOT = Path(__file__).resolve().parents[1]
CONFIG = ROOT / "examples" / "synthetic.json"
HUE = ROOT / "examples" / "hue-snapshot.synthetic.json"
CMD = [sys.executable, str(ROOT / "mcp_reference.py"),
       "--config", str(CONFIG), "--hue-snapshot", str(HUE)]
READ_ONLY_TOOLS = {"reconcile_preview", "desired_state", "hue_observations"}


def run_server(lines, expect_ready=True):
    proc = run_program(CMD, input="\n".join(lines) + "\n", text=True,
                       capture_output=True, timeout=5)
    if expect_ready:
        if proc.returncode != 0 or proc.stderr:
            raise AssertionError(
                f"MCP server failed: rc={proc.returncode} stderr={proc.stderr!r}")
    return [json.loads(x) for x in proc.stdout.splitlines()]


def padded_ping(line_len, pid):
    prefix = '{"jsonrpc":"2.0","id":%s,"method":"ping","params":{"pad":"' % json.dumps(pid)
    suffix = '"}}'
    line = prefix + "x" * (line_len - len(prefix) - len(suffix)) + suffix
    json.loads(line)  # guard: the constructed line must be valid JSON
    return line


class ReadOnlyLifecycle(unittest.TestCase):
    def test_initialize_list_call_ping_read_only(self):
        requests = [
            {"jsonrpc": "2.0", "id": "init", "method": "initialize",
             "params": {"protocolVersion": "2025-11-25"}},
            {"jsonrpc": "2.0", "method": "notifications/initialized"},
            {"jsonrpc": "2.0", "id": 2, "method": "tools/list"},
            {"jsonrpc": "2.0", "id": 3, "method": "tools/call",
             "params": {"name": "reconcile_preview", "arguments": {}}},
            {"jsonrpc": "2.0", "id": 4, "method": "tools/call",
             "params": {"name": "desired_state", "arguments": {}}},
            {"jsonrpc": "2.0", "id": 5, "method": "tools/call",
             "params": {"name": "hue_observations", "arguments": {}}},
            {"jsonrpc": "2.0", "id": 6, "method": "tools/list"},
            {"jsonrpc": "2.0", "id": 7, "method": "ping"},
        ]
        replies = run_server([json.dumps(r) for r in requests])
        self.assertEqual([r["id"] for r in replies],
                         ["init", 2, 3, 4, 5, 6, 7])
        init_reply, list_reply = replies[0], replies[1]
        self.assertEqual(init_reply["result"]["protocolVersion"], "2025-11-25")
        self.assertEqual(init_reply["result"]["serverInfo"]["name"],
                         "cave-smart-home-simulator")
        tools = {t["name"]: t for t in list_reply["result"]["tools"]}
        self.assertEqual(set(tools), READ_ONLY_TOOLS)
        for tool in tools.values():
            self.assertTrue(tool["annotations"]["readOnlyHint"])
            self.assertFalse(tool["annotations"]["destructiveHint"])
            self.assertTrue(tool["annotations"]["idempotentHint"])
            self.assertFalse(tool["annotations"]["openWorldHint"])
            self.assertEqual(tool["inputSchema"],
                             {"type": "object", "properties": {},
                              "additionalProperties": False})
        for reply in replies[2:5]:
            content = reply["result"]["content"]
            self.assertEqual(len(content), 1)
            self.assertEqual(content[0]["type"], "text")
            parsed = json.loads(content[0]["text"])
            if reply["id"] == 3:
                self.assertNotIn("structuredContent", reply["result"])
            else:
                self.assertEqual(reply["result"]["structuredContent"], parsed)
        self.assertIsInstance(json.loads(replies[2]["result"]["content"][0]["text"]), list)
        self.assertEqual(list_reply["result"]["tools"], replies[5]["result"]["tools"])
        self.assertEqual(replies[6]["result"], {})

    def test_hue_observations_suppresses_unknown_state(self):
        requests = [
            {"jsonrpc": "2.0", "id": 1, "method": "initialize",
             "params": {"protocolVersion": "2025-11-25"}},
            {"jsonrpc": "2.0", "method": "notifications/initialized"},
            {"jsonrpc": "2.0", "id": 2, "method": "tools/call",
             "params": {"name": "hue_observations", "arguments": {}}},
        ]
        replies = run_server([json.dumps(r) for r in requests])
        observations = replies[1]["result"]["structuredContent"]
        unknown = next(e for e in observations["entities"]
                       if e["id"].endswith("000007"))
        self.assertEqual(unknown["availability"], "unknown")
        self.assertIsNone(unknown["state"])
        self.assertNotIn('"on": false', json.dumps(observations))


class NoWritePath(unittest.TestCase):
    def test_no_write_tools_or_methods(self):
        requests = [
            {"jsonrpc": "2.0", "id": 1, "method": "initialize",
             "params": {"protocolVersion": "2025-11-25"}},
            {"jsonrpc": "2.0", "method": "notifications/initialized"},
            {"jsonrpc": "2.0", "id": 2, "method": "tools/list"},
            {"jsonrpc": "2.0", "id": 3, "method": "tools/call",
             "params": {"name": "set_desired_state", "arguments": {}}},
            {"jsonrpc": "2.0", "id": 4, "method": "tools/call",
             "params": {"name": "commit", "arguments": {}}},
            {"jsonrpc": "2.0", "id": 5, "method": "tools/call",
             "params": {"name": "hue_set_state", "arguments": {}}},
            {"jsonrpc": "2.0", "id": 6, "method": "tools/call",
             "params": {"name": "desired_state", "arguments": {"on": True}}},
        ]
        replies = run_server([json.dumps(r) for r in requests])
        names = [t["name"] for t in replies[1]["result"]["tools"]]
        self.assertEqual(set(names), READ_ONLY_TOOLS)
        self.assertFalse(any(any(w in n.lower() for w in ("set", "write", "commit",
                                                          "apply", "mutate", "delete"))
                             for n in names))
        self.assertEqual([r["error"]["code"] for r in replies[2:]],
                         [-32601] * 3 + [-32602])


class MalformedInput(unittest.TestCase):
    def test_malformed_requests_rejected_server_stays_healthy(self):
        lines = [
            '{"jsonrpc":"2.0","id":1,"method":"tools/list"}',
            '{"jsonrpc":"2.0","id":2,"method":"initialize","params":{"protocolVersion":"2024-11-05"}}',
            '{"jsonrpc":"2.0","id":3,"method":"initialize","params":{"protocolVersion":"2025-11-25"}}',
            '{"jsonrpc":"2.0","id":4,"method":"initialize","params":{"protocolVersion":"2025-11-25"}}',
            '{"jsonrpc":"2.0","method":"notifications/initialized"}',
            "this is not json",
            '{"jsonrpc":"2.0","id":5,"id":6,"method":"ping"}',
            '{"jsonrpc":"1.0","id":7,"method":"ping"}',
            '{"jsonrpc":"2.0","id":8,"method":42}',
            '{"jsonrpc":"2.0","id":true,"method":"ping"}',
            '{"jsonrpc":"2.0","id":9.5,"method":"ping"}',
            '[{"jsonrpc":"2.0","id":10,"method":"ping"}]',
            '{"jsonrpc":"2.0","id":11,"method":"bogus/method"}',
            '{"jsonrpc":"2.0","id":12,"method":"tools/call","params":{"name":"nope","arguments":{}}}',
            '{"jsonrpc":"2.0","id":13,"method":"ping"}',
            '{"jsonrpc":"2.0","method":"notifications/unknown"}',
        ]
        replies = run_server(lines)
        self.assertEqual(
            [(r["id"], r.get("error", {}).get("code", "result")) for r in replies],
            [(1, -32000), (2, -32602), (3, "result"), (4, -32600),
             (None, -32700), (None, -32700),
             (None, -32600), (None, -32600), (None, -32600),
             (None, -32600), (None, -32600),
             (11, -32601), (12, -32601), (13, "result")])
        self.assertEqual(replies[-1]["result"], {})

    def test_notification_before_initialize_produces_no_reply(self):
        replies = run_server(['{"jsonrpc":"2.0","method":"notifications/initialized"}'])
        self.assertEqual(replies, [])


class PayloadSizeBounds(unittest.TestCase):
    def test_line_at_and_over_64k_boundary(self):
        lines = [padded_ping(65535, "max"),
                 padded_ping(65536, "overflow"),
                 '{"jsonrpc":"2.0","id":"after","method":"ping"}']
        replies = run_server(lines)
        self.assertEqual(len(replies), 1)
        self.assertEqual(replies[0]["id"], "max")
        self.assertEqual(replies[0]["result"], {})

    def test_malformed_oversized_line_closes_quietly(self):
        lines = ['{"jsonrpc":"2.0","id":1,"method":"ping"', "x" * 65600,
                 '{"jsonrpc":"2.0","id":2,"method":"ping"}']
        replies = run_server(lines)
        self.assertEqual([r["id"] for r in replies], [None])
        self.assertEqual(replies[0]["error"]["code"], -32700)


if __name__ == "__main__":
    unittest.main()
