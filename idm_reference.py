"""Synthetic IDM Navigator 4122 decoded-value contract; no device or wire I/O.

Only the official Rev.11 `FLOAT` / `RO` / kW field is accepted. The decoder
handles an already decoded integer or decimal-text value, never Modbus bytes.
Freshness is a synthetic caller-supplied TTL, not an IDM firmware contract.
"""
from __future__ import annotations

import json
from pathlib import Path
import re

from adapter_envelope import validated_freshness
from reconcile import _strict_object

SCHEMA_VERSION = 1
SOURCE_REVISION = "812584_Rev.11"
FIELD_ADDRESS = 4122
FIELD_TYPE = "FLOAT"
FIELD_ACCESS = "RO"
FIELD_UNIT = "kW"
MAX_TIME_S = 2**63 - 1
MAX_FIXTURE_BYTES = 524_288
MAX_VALUE_CHARS = 64
_MAX_INTEGER = 10**MAX_VALUE_CHARS - 1
_MIN_INTEGER = -(10**(MAX_VALUE_CHARS - 1) - 1)
_DECIMAL = re.compile(r"-?(?:0|[1-9][0-9]*)(?:\.[0-9]+)?\Z")
_EXPONENT = re.compile(r"-?(?:[0-9]+(?:\.[0-9]*)?|\.[0-9]+)[eE][+-]?[0-9]+\Z")
_SPECIAL = {"nan", "+nan", "-nan", "inf", "+inf", "-inf",
            "infinity", "+infinity", "-infinity"}


def _require(condition):
    if not condition:
        raise ValueError("invalid IDM snapshot")


def _canonical_decimal(value):
    """Return (quality, canonical text), with no binary float or physical range."""
    if type(value) is int:
        if value < _MIN_INTEGER or value > _MAX_INTEGER:
            return "invalid", None
        text = str(value)
    elif type(value) is str:
        text = value
    else:
        return "unsupported", None
    if len(text) > MAX_VALUE_CHARS:
        return "invalid", None
    if text.lower() in _SPECIAL or _EXPONENT.fullmatch(text):
        return "unsupported", None
    if not _DECIMAL.fullmatch(text):
        return "invalid", None
    negative = text.startswith("-")
    unsigned = text[1:] if negative else text
    integer, separator, fraction = unsigned.partition(".")
    fraction = fraction.rstrip("0")
    if not separator or not fraction:
        if int(integer) == 0:
            return "available", "0"
        return "available", ("-" if negative else "") + integer
    if int(integer) == 0 and not fraction.strip("0"):
        return "available", "0"
    return "available", ("-" if negative else "") + integer + "." + fraction


def _observation(quality, fresh, value=None):
    return {
        "quality": "stale" if quality == "available" and not fresh else quality,
        "value": value if quality == "available" and fresh else None,
        "unit": FIELD_UNIT,
        "address": FIELD_ADDRESS,
        "type": FIELD_TYPE,
        "access": FIELD_ACCESS,
    }


def decode_snapshot(snapshot):
    """Decode one bounded structured value with explicit quality and exact unit."""
    fresh = validated_freshness(snapshot, _require)

    field = snapshot["field"]
    if field is None:
        observation = _observation("missing", fresh)
    else:
        _require(type(field) is dict)
        metadata = {"address", "type", "access", "unit"}
        _require(metadata <= set(field) and set(field) <= metadata | {"value"})
        if (type(field["address"]) is not int
                or field["address"] != FIELD_ADDRESS
                or field["type"] != FIELD_TYPE
                or field["access"] != FIELD_ACCESS or field["unit"] != FIELD_UNIT):
            observation = _observation("unsupported", fresh)
        elif "value" not in field:
            observation = _observation("missing", fresh)
        else:
            quality, value = _canonical_decimal(field["value"])
            observation = _observation(quality, fresh, value)
    return {
        "schema_version": SCHEMA_VERSION,
        "synthetic": True,
        "source_revision": SOURCE_REVISION,
        "fresh": fresh,
        "observation": observation,
    }


def project_snapshot(snapshot):
    """Project one decoded observation into the bounded read-only MCP shape."""
    decoded = decode_snapshot(snapshot)
    observation = decoded["observation"]
    source_quality = observation["quality"]
    if source_quality == "available":
        quality = "fresh"
    elif source_quality in ("stale", "unsupported"):
        quality = source_quality
    else:
        quality = "unavailable"
    return {
        "schema_version": SCHEMA_VERSION,
        "source": "idm-navigator-4122-simulation",
        "synthetic": True,
        "source_revision": SOURCE_REVISION,
        "captured_s": snapshot["captured_s"],
        "as_of_s": snapshot["as_of_s"],
        "ttl_s": snapshot["ttl_s"],
        "observation": {
            "quality": quality,
            "value": observation["value"] if quality == "fresh" else None,
            "unit": FIELD_UNIT,
            "address": FIELD_ADDRESS,
            "type": FIELD_TYPE,
            "access": FIELD_ACCESS,
        },
    }


def load_idm_snapshot(path: Path):
    """Read a bounded synthetic fixture and return its read-only projection."""
    def invalid_constant(_):
        raise ValueError("invalid nonfinite JSON number")

    with path.open("rb") as stream:
        content = stream.read(MAX_FIXTURE_BYTES + 1)
    _require(len(content) <= MAX_FIXTURE_BYTES)
    snapshot = json.loads(content.decode("utf-8"),
                          object_pairs_hook=_strict_object,
                          parse_constant=invalid_constant)
    return project_snapshot(snapshot)
