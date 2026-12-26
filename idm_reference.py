"""Synthetic IDM Navigator 4122 decoded-value contract; no device or wire I/O.

Only the official Rev.11 `FLOAT` / `RO` / kW field is accepted. The decoder
handles an already decoded integer or decimal-text value, never Modbus bytes.
Freshness is a synthetic caller-supplied TTL, not an IDM firmware contract.
"""
from __future__ import annotations

import re

SCHEMA_VERSION = 1
SOURCE_REVISION = "812584_Rev.11"
FIELD_ADDRESS = 4122
FIELD_TYPE = "FLOAT"
FIELD_ACCESS = "RO"
FIELD_UNIT = "kW"
MAX_TIME_S = 2**63 - 1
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


def _time(snapshot, name):
    value = snapshot[name]
    _require(type(value) is int and 0 <= value <= MAX_TIME_S)
    return value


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
    _require(type(snapshot) is dict)
    _require(set(snapshot) == {
        "schema_version", "synthetic", "captured_s", "as_of_s", "ttl_s", "field",
    })
    _require(type(snapshot["schema_version"]) is int
             and snapshot["schema_version"] == SCHEMA_VERSION)
    _require(snapshot["synthetic"] is True)
    captured = _time(snapshot, "captured_s")
    as_of = _time(snapshot, "as_of_s")
    ttl = snapshot["ttl_s"]
    _require(type(ttl) is int and 0 < ttl <= MAX_TIME_S)
    _require(captured <= as_of)
    fresh = as_of - captured < ttl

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
