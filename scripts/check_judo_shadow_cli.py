#!/usr/bin/env python3
"""Independent normalized JUDO fixture and rejection check; no I/O to device."""
import json
import subprocess
import sys
from pathlib import Path

fixture = Path(__file__).resolve().parents[1] / "fixtures" / "judo-status-v1.json"
cases = json.loads(fixture.read_text(encoding="utf-8"))["cases"]
if len(cases) != 20:
    raise SystemExit("fixture count mismatch")
binary = sys.argv[1]
prefix = sys.argv[2:]
for case in cases:
    argv = [str(int(value)) for value in case["args"]]
    result = subprocess.run([binary, *prefix, *argv], capture_output=True, text=True, timeout=5)
    want = dict(zip(("status_class", "literal_leakage", "reported_open_valid"), case["expected"], strict=True))
    want["mode"] = "shadow_only"
    if result.returncode or len(result.stdout.splitlines()) != 1 or json.loads(result.stdout) != want:
        raise SystemExit(f"CLI FAIL {case['id']}: {result.returncode} {result.stdout!r}")
    print(f"CLI PASS {case['id']}")
base = ["68", "4", "64", "1", "1", "0"]
invalid = [
    base[:-1],
    base + ["0"],
    ["256", *base[1:]],
    [base[0], "256", *base[2:]],
    [*base[:2], "4294967296", *base[3:]],
    [*base[:2], "-1", *base[3:]],
    [*base[:3], "2", *base[4:]],
    [*base[:4], "2", base[5]],
    [*base[:5], "2"],
    ["wrong", *base[1:]],
]
for idx, argv in enumerate(invalid):
    result = subprocess.run([binary, *prefix, *argv], capture_output=True, text=True, timeout=5)
    if result.returncode != 2 or result.stdout != "":
        raise SystemExit(f"invalid CLI case {idx} unexpectedly accepted: {result.returncode} {result.stdout!r}")
print(f"CLI {len(cases)} valid and {len(invalid)} invalid cases PASS; no device access")
