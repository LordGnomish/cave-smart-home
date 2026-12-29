"""Synthetic strict UTF-8 bounded stdio framing and recovery tests."""
import io
import json
from pathlib import Path
import sys
import unittest

from security.run_program import run_program
from mcp_reference import MAX_STDIO_FRAME_BYTES, _read_stdio_frame

ROOT = Path(__file__).resolve().parents[1]
CMD = [sys.executable, str(ROOT / "mcp_reference.py"),
       "--config", str(ROOT / "examples" / "synthetic.json")]


def ping_bytes(pid, ensure_ascii=True):
    return json.dumps({"jsonrpc": "2.0", "id": pid, "method": "ping"},
                      ensure_ascii=ensure_ascii, separators=(",", ":")).encode("utf-8")


def padded_utf8_ping(payload_bytes, pid):
    prefix = (b'{"jsonrpc":"2.0","id":' + json.dumps(pid).encode("utf-8")
              + b',"method":"ping","params":{"pad":"')
    suffix = b'"}}'
    padding = payload_bytes - len(prefix) - len(suffix)
    payload = prefix + "ü".encode("utf-8") * (padding // 2) + b"x" * (padding % 2) + suffix
    if not (len(payload) == payload_bytes):
        raise AssertionError("fixture validation failed: 27")
    json.loads(payload.decode("utf-8"))
    return payload


def run_bytes(payload):
    proc = run_program(CMD, input=payload, capture_output=True, timeout=5)
    if proc.returncode != 0 or proc.stderr:
        raise AssertionError(f"server failed: rc={proc.returncode} stderr={proc.stderr!r}")
    return [json.loads(line) for line in proc.stdout.splitlines()]


def outcomes(replies):
    return [(reply["id"], reply.get("error", {}).get("code", "result"))
            for reply in replies]


class BoundedRead(unittest.TestCase):
    def test_actual_read_is_bounded_and_frame_statuses_are_explicit(self):
        class GuardedStream:
            def __init__(self, payload):
                self.payload = payload
                self.limits = []

            def readline(self, limit):
                self.limits.append(limit)
                if limit > MAX_STDIO_FRAME_BYTES + 1:
                    raise AssertionError("unbounded read attempted")
                return self.payload[:limit]

        guarded = GuardedStream(b"x" * (MAX_STDIO_FRAME_BYTES + 2))
        self.assertEqual(_read_stdio_frame(guarded), ("oversize", None))
        self.assertEqual(guarded.limits, [MAX_STDIO_FRAME_BYTES + 1])
        self.assertEqual(_read_stdio_frame(io.BytesIO(b"")), ("eof", None))
        self.assertEqual(_read_stdio_frame(io.BytesIO(b"{}")), ("eof", None))
        self.assertEqual(_read_stdio_frame(io.BytesIO(b"{}\n")), ("frame", b"{}"))


class StrictUtf8(unittest.TestCase):
    def test_utf16_and_utf32_are_rejected_then_valid_utf8_recovers(self):
        message = ping_bytes("legacy").decode("utf-8")
        payload = (message.encode("utf-16-be") + b"\x00\n"
                   + message.encode("utf-32-be") + b"\x00\x00\x00\n"
                   + ping_bytes("after") + b"\n")
        self.assertEqual(outcomes(run_bytes(payload)),
                         [(None, -32700), (None, -32700), ("after", "result")])

    def test_invalid_utf8_and_bom_are_rejected_then_recover(self):
        payload = (b"\xff\n" + b"\xef\xbb\xbf" + ping_bytes("bom") + b"\n"
                   + ping_bytes("after") + b"\n")
        self.assertEqual(outcomes(run_bytes(payload)),
                         [(None, -32700), (None, -32700), ("after", "result")])

    def test_crlf_and_multibyte_utf8_preserve_normal_semantics(self):
        payload = ping_bytes("unicode", ensure_ascii=False) + b"\r\n"
        self.assertEqual(outcomes(run_bytes(payload)), [("unicode", "result")])


class ExplicitEof(unittest.TestCase):
    def test_unterminated_valid_final_frame_is_not_processed(self):
        self.assertEqual(run_bytes(ping_bytes("partial")), [])

    def test_malformed_partial_eof_is_quiet_not_a_parse_error(self):
        self.assertEqual(run_bytes(b'{"jsonrpc":'), [])

    def test_bare_cr_does_not_delimit_a_frame(self):
        self.assertEqual(run_bytes(ping_bytes("cr") + b"\r"), [])

    def test_complete_newline_then_clean_eof_preserves_reply(self):
        self.assertEqual(outcomes(run_bytes(ping_bytes("done") + b"\n")),
                         [("done", "result")])
        self.assertEqual(run_bytes(b""), [])


class RecoveryAndBounds(unittest.TestCase):
    def test_empty_and_embedded_newline_frames_reject_then_recover(self):
        payload = (b"\n" + b'{"jsonrpc":"2.0","id":1,"method":"ping","params":{"pad":"a\nb"}}\n'
                   + ping_bytes("after") + b"\n")
        replies = run_bytes(payload)
        self.assertEqual(outcomes(replies),
                         [(None, -32700), (None, -32700), (None, -32700), ("after", "result")])

    def test_nonfinite_json_still_rejects_and_recovers(self):
        payload = (b'{"jsonrpc":"2.0","id":1,"method":"ping","params":{"x":NaN}}\n'
                   + ping_bytes("after") + b"\n")
        self.assertEqual(outcomes(run_bytes(payload)),
                         [(None, -32700), ("after", "result")])

    def test_oversize_closes_quietly_without_reading_recovery_frame(self):
        payload = b"x" * (MAX_STDIO_FRAME_BYTES + 1) + b"\n" + ping_bytes("after") + b"\n"
        self.assertEqual(run_bytes(payload), [])

    def test_multibyte_exact_boundary_and_oversize(self):
        maximum = padded_utf8_ping(MAX_STDIO_FRAME_BYTES - 1, "maximum")
        overflow = padded_utf8_ping(MAX_STDIO_FRAME_BYTES, "overflow")
        replies = run_bytes(maximum + b"\n" + overflow + b"\n" + ping_bytes("after") + b"\n")
        self.assertEqual(outcomes(replies), [("maximum", "result")])


if __name__ == "__main__":
    unittest.main()
