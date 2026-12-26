"""Synthetic Home Assistant state observation contract; no connection or commands.

The input is one canonical state object as returned by REST GET /api/states/
<entity_id> or WebSocket get_states, wrapped in Cave's explicit collection
and expected-entity binding envelope. Returned entity identity must match the
expectation exactly. HA source timestamps are never used as collection time.
Entity domains, attributes, and state values have no device-specific meaning.
"""
from __future__ import annotations

from datetime import datetime
from pathlib import Path
import re

from adapter_envelope import validated_freshness
from reconcile import _read_json_file, valid_id

SCHEMA_VERSION = 1
SOURCE = "home-assistant-state-simulation"
MAX_FIXTURE_BYTES = 262_144
MAX_ENTITY_ID_CHARS = 255
MAX_STATE_CHARS = 255
MAX_TIMESTAMP_CHARS = 64

_OBJECT_ID = r"(?!_)[\da-z_]+(?<!_)"
_DOMAIN = r"(?!.+__)" + _OBJECT_ID
_ENTITY_ID = re.compile(_DOMAIN + r"\." + _OBJECT_ID + r"\Z")
_TIMESTAMP = re.compile(
    r"\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}"
    r"(?:\.\d{1,6})?(?:Z|[+-]\d{2}:\d{2})\Z"
)
_ENVELOPE_KEYS = ("schema_version", "synthetic", "captured_s", "as_of_s", "ttl_s")
_STATE_KEYS = {
    "entity_id", "state", "attributes", "last_changed", "last_reported",
    "last_updated", "context",
}


def _require(condition):
    if not condition:
        raise ValueError("invalid Home Assistant snapshot")


def _valid_entity_id(value):
    return (type(value) is str and len(value) <= MAX_ENTITY_ID_CHARS
            and _ENTITY_ID.fullmatch(value) is not None)


def _valid_timestamp(value):
    if type(value) is not str or len(value) > MAX_TIMESTAMP_CHARS:
        return False
    if _TIMESTAMP.fullmatch(value) is None:
        return False
    try:
        # %f accepts 1-6 digits consistently on every supported Python version.
        format_string = "%Y-%m-%dT%H:%M:%S.%f%z" if "." in value else "%Y-%m-%dT%H:%M:%S%z"
        datetime.strptime(value, format_string)
    except ValueError:
        return False
    return True


def decode_snapshot(snapshot):
    """Decode one opaque resource status with explicit collection freshness."""
    _require(type(snapshot) is dict)
    _require(set(snapshot) == {*_ENVELOPE_KEYS, "resource_id", "expected_entity_id", "state"})
    envelope = {key: snapshot[key] for key in _ENVELOPE_KEYS}
    envelope["field"] = snapshot["state"]
    fresh = validated_freshness(envelope, _require)
    resource_id = snapshot["resource_id"]
    _require(type(resource_id) is str and valid_id(resource_id)
             and bool(resource_id.split(".", 1)[0]))
    expected_entity_id = snapshot["expected_entity_id"]
    _require(_valid_entity_id(expected_entity_id))

    state = snapshot["state"]
    if state is None:
        quality = "missing"
        source_entity_id = None
    else:
        _require(type(state) is dict and set(state) == _STATE_KEYS)
        entity_id = state["entity_id"]
        _require(_valid_entity_id(entity_id))
        _require(entity_id == expected_entity_id)
        source_entity_id = entity_id
        _require(type(state["attributes"]) is dict)
        _require(type(state["context"]) is dict)
        _require(all(_valid_timestamp(state[key])
                     for key in ("last_changed", "last_reported", "last_updated")))
        value = state["state"]
        _require(type(value) is str and len(value) <= MAX_STATE_CHARS)
        if value in ("unknown", "unavailable"):
            quality = "unavailable"
        elif fresh:
            quality = "available"
        else:
            quality = "stale"

    return {
        "schema_version": SCHEMA_VERSION,
        "synthetic": True,
        "fresh": fresh,
        "resource_status": {
            "id": resource_id,
            "expected_entity_id": expected_entity_id,
            "source_entity_id": source_entity_id,
            "quality": quality,
            "observed": state["state"] if quality == "available" else None,
            "observed_s": snapshot["captured_s"],
        },
    }


def project_snapshot(snapshot):
    """Project the decoder into the bounded read-only MCP observation shape."""
    decoded = decode_snapshot(snapshot)
    status = decoded["resource_status"]
    source_quality = status["quality"]
    if source_quality == "available":
        quality = "fresh"
    elif source_quality == "stale":
        quality = "stale"
    else:
        quality = "unavailable"
    return {
        "schema_version": SCHEMA_VERSION,
        "source": SOURCE,
        "synthetic": True,
        "captured_s": snapshot["captured_s"],
        "as_of_s": snapshot["as_of_s"],
        "ttl_s": snapshot["ttl_s"],
        "resource_status": {
            "id": status["id"],
            "expected_entity_id": status["expected_entity_id"],
            "source_entity_id": status["source_entity_id"],
            "quality": quality,
            "observed": status["observed"] if quality == "fresh" else None,
            "observed_s": status["observed_s"],
        },
    }


def load_homeassistant_snapshot(path: Path):
    """Read one bounded regular-file synthetic HA state observation."""
    try:
        snapshot = _read_json_file(path, MAX_FIXTURE_BYTES)
    except ValueError as error:
        if str(error) in {
                "configuration is not a regular file",
                "configuration exceeds 262144-byte size bound",
                "configuration exceeds nesting bound"}:
            raise ValueError("invalid Home Assistant snapshot") from None
        raise
    return project_snapshot(snapshot)
