#!/usr/bin/env python3
"""Independent Zehnder normalized CLI contract tests; no device access."""
import json
import subprocess
import sys
from pathlib import Path

fixture = Path(__file__).resolve().parents[1] / "fixtures" / "zehnder-quality-v1.json"
cases = json.loads(fixture.read_text(encoding="utf-8"))["cases"]
if len(cases) != 26:
    raise SystemExit("fixture count mismatch")
binary = sys.argv[1]
prefix = sys.argv[2:]
for case in cases:
    argv = [str(int(value)) for value in case["input"]]
    result = subprocess.run([binary, *prefix, *argv], capture_output=True, text=True, timeout=5)
    want = {"quality": case["expected"], "mode": "shadow_only"}
    if result.returncode or len(result.stdout.splitlines()) != 1 or json.loads(result.stdout) != want:
        raise SystemExit(f"CLI FAIL {case['name']}: {result.returncode} {result.stdout!r}")
    print(f"CLI PASS {case['name']}")
base = ["0", "1", "1", "1", "1", "0", "420", "1"]
invalid = [
    base[:-1],
    base + ["0"],
    base + ["garbage"],
    ["256", *base[1:]],
    ["-1", *base[1:]],
    ["garbage", *base[1:]],
    [*base[:6], "4294967296", base[7]],
    [*base[:6], "-1", base[7]],
    [*base[:6], "garbage", base[7]],
]
for flag in (1, 2, 3, 4, 5, 7):
    argv = base.copy()
    argv[flag] = "2"
    invalid.append(argv)
for idx, argv in enumerate(invalid):
    result = subprocess.run([binary, *prefix, *argv], capture_output=True, text=True, timeout=5)
    if result.returncode != 2 or result.stdout != "":
        raise SystemExit(f"invalid CLI case {idx} unexpectedly accepted: {result.returncode} {result.stdout!r}")
print(f"CLI {len(cases)} valid and {len(invalid)} invalid cases PASS; no device access")
