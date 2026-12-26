"""Executable *reference model*. No transport, secrets or device write path."""
from __future__ import annotations

import argparse
import hashlib
import json
import os
import stat
from pathlib import Path
from typing import Any

POLICY = {
    "window": ("HA", {"open", "closed"}, {"weather_safe", "daylight"}),
    "light": ("HA", {"on", "off"}, set()),
    "energy": ("energy", {"observe"}, set()),
}
REQUIRED = {
    "id", "domain", "owner", "desired", "observed", "observed_s",
    "ttl_s", "revision", "hold", "pending", "gates", "gates_s",
}
# Proposed external-input contract: reject before parsing, without echoing raw data.
MAX_CONFIG_BYTES = 1024 * 1024
MAX_RESOURCES = 1024
MAX_NESTING = 64


def integer(value: Any) -> bool:
    return type(value) is int and value >= 0


def valid_id(value: Any) -> bool:
    return isinstance(value, str) and len(value) <= 64 and "." in value and bool(value.split(".", 1)[1]) and all(
        c.isascii() and (c.isalnum() or c in ".-_") for c in value)


def evaluate(resource: Any, now: int, generation: int, duplicates: set[str]) -> dict:
    key = resource.get("id") if type(resource) is dict else None
    key = key if valid_id(key) else "invalid"

    def decision(reason: str, action: str = "blocked") -> dict:
        return {"id": key, "decision": action, "reason": reason}

    if type(resource) is not dict or set(resource) != REQUIRED or key == "invalid":
        return decision("invalid-resource")
    kind = key.split(".", 1)[0]
    if kind not in POLICY:
        return decision("unknown-resource-kind")
    if key in duplicates:
        return decision("duplicate-owner")
    owner, states, required_gates = POLICY[kind]
    if resource["owner"] != owner or resource["domain"] != owner:
        return decision("wrong-controller")
    if any(not isinstance(resource[s], str) or resource[s] not in states for s in ("desired", "observed")):
        return decision("invalid-state")
    if not all(integer(resource[s]) for s in ("observed_s", "ttl_s", "revision", "gates_s")):
        return decision("invalid-metadata")
    if resource["ttl_s"] == 0:
        return decision("invalid-ttl")
    if type(resource["hold"]) is not bool or type(resource["pending"]) is not bool:
        return decision("invalid-intent")
    if resource["hold"]:
        return decision("owner-hold")
    if resource["pending"]:
        return decision("outstanding-proposal")
    if not 0 <= now - resource["observed_s"] < resource["ttl_s"]:
        return decision("stale-observation")
    gates = resource["gates"]
    if type(gates) is not dict or set(gates) != required_gates or any(type(v) is not bool for v in gates.values()):
        return decision("unknown-safety")
    if required_gates and not 0 <= now - resource["gates_s"] < resource["ttl_s"]:
        return decision("stale-safety")
    if not all(gates.values()):
        return decision("safety-gate")
    if resource["desired"] == resource["observed"]:
        return decision("converged", "noop")
    result = decision("safe-drift", "proposal-only")
    result.update({
        "controller": owner, "desired": resource["desired"],
        "expected_observed": resource["observed"],
        "expected_revision": resource["revision"],
        "config_generation": generation,
        "valid_until_s_exclusive": min(resource["observed_s"], resource["gates_s"]) + resource["ttl_s"] if required_gates else resource["observed_s"] + resource["ttl_s"],
        "proposal_id": hashlib.sha256(json.dumps({"generation": generation, **resource}, sort_keys=True, separators=(",", ":")).encode()).hexdigest(),
    })
    return result


def plan(config: dict) -> list[dict]:
    if (type(config) is not dict or set(config) != {"schema_version", "generation", "now_s", "resources"}
            or type(config["schema_version"]) is not int or config["schema_version"] != 1
            or not integer(config["generation"]) or not integer(config["now_s"])
            or type(config["resources"]) is not list):
        raise ValueError("invalid fixture")
    resources = config["resources"]
    if len(resources) > MAX_RESOURCES:
        raise ValueError("configuration exceeds 1024-resource bound")
    counts: dict[str, int] = {}
    for r in resources:
        if type(r) is dict and valid_id(r.get("id")):
            counts[r["id"]] = counts.get(r["id"], 0) + 1
    duplicates = {k for k, n in counts.items() if n > 1}
    return sorted(
        (evaluate(r, config["now_s"], config["generation"], duplicates) for r in resources),
        key=lambda r: json.dumps(r, sort_keys=True),
    )


def _strict_object(pairs: list[tuple[str, Any]]) -> dict:
    obj = {}
    for key, value in pairs:
        if key in obj:
            raise ValueError("duplicate JSON field")
        obj[key] = value
    return obj


def _reject_constant(_: str) -> None:
    raise ValueError("invalid nonfinite JSON number")


def _check_nesting(content: bytes) -> None:
    """Linear pre-decode admission bound: at most MAX_NESTING container levels.

    Scans raw bytes once, tracking string state so braces and brackets inside
    JSON strings (including escaped quotes and backslashes) never count. This
    is an admission bound, not a syntax parser: unbalanced or malformed input
    that fits the bound is left to json.loads. Deterministic on every
    interpreter, independent of the decoder's recursion guard. Raises
    ValueError with a fixed, data-free message on excess depth.
    """
    depth = 0
    in_string = False
    escaped = False
    for byte in content:
        if in_string:
            if escaped:
                escaped = False
            elif byte == 0x5C:  # backslash
                escaped = True
            elif byte == 0x22:  # quote
                in_string = False
        elif byte == 0x22:
            in_string = True
        elif byte == 0x7B or byte == 0x5B:  # { or [
            depth += 1
            if depth > MAX_NESTING:
                raise ValueError("configuration exceeds nesting bound")
        elif byte == 0x7D or byte == 0x5D:  # } or ]
            depth -= 1


def load_config(path: Path) -> dict:
    """Load an operator-provided simulation snapshot; validate without echoing values.

    Enforces the proposed external-input contract before parsing: only regular
    files are accepted (opened non-blocking so non-regular input fails instead
    of hanging), the file is read as bytes with a single read of at most
    MAX_CONFIG_BYTES + 1, and input over the byte bound is rejected from the
    bytes actually read — never from size metadata — before UTF-8 decoding or
    JSON parsing. The MAX_RESOURCES count bound is enforced by plan(), so file
    and in-memory plans are checked identically. Both bounds raise ValueError
    with a fixed, data-free message. Non-finite numeric constants are rejected
    at parse time via parse_constant. A separate linear pre-decode scan
    (_check_nesting) enforces a documented bound of at most MAX_NESTING (64)
    JSON container levels, ignoring string contents, so deeply nested input is
    rejected deterministically on every interpreter — before UTF-8 decoding or
    JSON parsing — with a fixed, data-free message at every entry point (CLI
    and MCP startup alike).
    """
    fd = os.open(path, os.O_RDONLY | os.O_NONBLOCK)
    try:
        if not stat.S_ISREG(os.fstat(fd).st_mode):
            raise ValueError("configuration is not a regular file")
        stream = os.fdopen(fd, "rb")
    except BaseException:
        os.close(fd)
        raise
    with stream:
        content = stream.read(MAX_CONFIG_BYTES + 1)
    if len(content) > MAX_CONFIG_BYTES:
        raise ValueError("configuration exceeds 1048576-byte size bound")
    _check_nesting(content)
    config = json.loads(content.decode("utf-8"), object_pairs_hook=_strict_object,
                        parse_constant=_reject_constant)
    decisions = plan(config)
    invalid = {
        "invalid-resource", "unknown-resource-kind", "duplicate-owner",
        "wrong-controller", "invalid-state", "invalid-metadata",
        "invalid-ttl", "invalid-intent", "unknown-safety",
    }
    # Validate all structural fields even if a policy hold would mask a later gate.
    for resource in config["resources"]:
        if type(resource) is not dict:
            raise ValueError("invalid resource")
        if resource.get("id", "").split(".", 1)[0] not in POLICY:
            raise ValueError("unknown resource kind")
        required = POLICY[resource["id"].split(".", 1)[0]][2]
        gates = resource.get("gates")
        if type(gates) is not dict or set(gates) != required or any(type(v) is not bool for v in gates.values()):
            raise ValueError("invalid safety gates")
    if any(d["reason"] in invalid for d in decisions):
        raise ValueError("invalid resource schema or ownership")
    return config


def config_argument(parser: argparse.ArgumentParser) -> dict:
    parser.add_argument("--config", type=Path, required=True,
                        help="external versioned JSON simulation snapshot")
    args = parser.parse_args()
    try:
        return load_config(args.config)
    except (OSError, ValueError, UnicodeError, AttributeError, KeyError, TypeError):
        parser.exit(2, "cave-smart-home: invalid or unreadable configuration\n")


def load_fixture() -> dict:
    """Source-tree tests only; installed products require explicit config."""
    return load_config(Path(__file__).parent / "examples" / "synthetic.json")


def main():
    parser = argparse.ArgumentParser(description="cave-smart-home dry-run planner")
    config = config_argument(parser)
    print(json.dumps(plan(config), indent=2))


if __name__ == "__main__":
    main()
