#!/usr/bin/env python3
"""Independent CLI contract check. No implementation or physical I/O."""
import json
import subprocess
import sys
from pathlib import Path

fixture = Path(__file__).resolve().parents[1] / "fixtures" / "hue-observation-v1.json"
cases = json.loads(fixture.read_text(encoding="utf-8"))["cases"]
if len(cases) != 20:
    raise SystemExit("fixture count mismatch")
binary = sys.argv[1]
prefix = sys.argv[2:]
for case in cases:
    argv = [str(int(value)) for value in case["input"]]
    result = subprocess.run([binary, *prefix, *argv], capture_output=True, text=True, timeout=5)
    want = {"reported_power_class": case["expected"][0], "brightness_usable": case["expected"][1], "mode": "shadow_only"}
    if result.returncode or len(result.stdout.splitlines()) != 1 or json.loads(result.stdout) != want:
        raise SystemExit(f"CLI FAIL {case['name']}: {result.returncode} {result.stdout!r}")
    print(f"CLI PASS {case['name']}")
base = ["1", "1", "1", "1", "1", "1", "1", "1", "100"]
invalid = [
    base[:-1],
    base + ["0"],
    ["2", *base[1:]],
    ["-1", *base[1:]],
    ["wrong", *base[1:]],
    ["4294967296", *base[1:]],
    [*base[:-1], "65536"],
    [*base[:-1], "-1"],
    [*base[:-1], "junk"],
]
for idx, argv in enumerate(invalid):
    result = subprocess.run([binary, *prefix, *argv], capture_output=True, text=True, timeout=5)
    if result.returncode != 2 or result.stdout != "":
        raise SystemExit(f"invalid CLI case {idx} unexpectedly accepted: {result.returncode} {result.stdout!r}")
print(f"CLI {len(cases)} valid and {len(invalid)} invalid cases PASS; no device access")
