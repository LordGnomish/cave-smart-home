"""Shared strict envelope validation for matching synthetic telemetry adapters."""
from __future__ import annotations

SCHEMA_VERSION = 1
MAX_TIME_S = 2**63 - 1


def validated_freshness(snapshot, require):
    """Validate the common envelope and return its synthetic freshness flag."""
    require(type(snapshot) is dict)
    require(set(snapshot) == {
        "schema_version", "synthetic", "captured_s", "as_of_s", "ttl_s", "field",
    })
    require(type(snapshot["schema_version"]) is int
            and snapshot["schema_version"] == SCHEMA_VERSION)
    require(snapshot["synthetic"] is True)
    captured = _time(snapshot, "captured_s", require)
    as_of = _time(snapshot, "as_of_s", require)
    ttl = snapshot["ttl_s"]
    require(type(ttl) is int and 0 < ttl <= MAX_TIME_S)
    require(captured <= as_of)
    return as_of - captured < ttl


def _time(snapshot, name, require):
    value = snapshot[name]
    require(type(value) is int and 0 <= value <= MAX_TIME_S)
    return value
