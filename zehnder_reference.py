"""Synthetic Zehnder ComfoAirQ/Flex decoded-value contract; no device or wire I/O.

Only the official ComfoConnect PRO CO2 sensor zone 1 input register is accepted.
The decoder handles an already decoded unsigned integer, never Modbus bytes.
Freshness is a synthetic caller-supplied TTL, not a Zehnder firmware contract.
"""
from __future__ import annotations

from pathlib import Path

from adapter_envelope import validated_freshness
from reconcile import _read_json_file

SCHEMA_VERSION = 1
SOURCE_REVISION = "Zehnder Installer Manual_REV00-08-2025"
INTERFACE_REVISION = 137
GATEWAY = "ComfoConnect PRO"
DEVICE_FAMILY = "ComfoAirQ/Flex"
FIELD_TABLE = "input registers"
FIELD_ADDRESS = 0x0012
FIELD_NAME = "CO2 sensor zone 1"
FIELD_ACCESS = "R"
FIELD_TYPE = "ushort"
FIELD_UNIT = "ppm"
MAX_TIME_S = 2**63 - 1
MAX_FIXTURE_BYTES = 524_288
MAX_VALUE = 2**16 - 1
_EXPECTED_METADATA = {
    "gateway": GATEWAY,
    "device_family": DEVICE_FAMILY,
    "table": FIELD_TABLE,
    "address": FIELD_ADDRESS,
    "name": FIELD_NAME,
    "access": FIELD_ACCESS,
    "type": FIELD_TYPE,
    "unit": FIELD_UNIT,
}


def _require(condition):
    if not condition:
        raise ValueError("invalid Zehnder snapshot")


def _metadata_supported(field):
    for key, expected in _EXPECTED_METADATA.items():
        value = field[key]
        if type(value) is not type(expected) or value != expected:
            return False
    return True


def _observation(quality, fresh, value=None):
    return {
        "quality": "stale" if quality == "available" and not fresh else quality,
        "value": value if quality == "available" and fresh else None,
        "gateway": GATEWAY,
        "device_family": DEVICE_FAMILY,
        "table": FIELD_TABLE,
        "address": FIELD_ADDRESS,
        "name": FIELD_NAME,
        "access": FIELD_ACCESS,
        "type": FIELD_TYPE,
        "unit": FIELD_UNIT,
    }


def decode_snapshot(snapshot):
    """Decode one bounded structured CO2 value with explicit quality and unit."""
    fresh = validated_freshness(snapshot, _require)

    field = snapshot["field"]
    if field is None:
        observation = _observation("missing", fresh)
    else:
        _require(type(field) is dict)
        metadata = set(_EXPECTED_METADATA)
        _require(metadata <= set(field) and set(field) <= metadata | {"value"})
        if not _metadata_supported(field):
            observation = _observation("unsupported", fresh)
        elif "value" not in field:
            observation = _observation("missing", fresh)
        else:
            value = field["value"]
            if type(value) is not int:
                observation = _observation("unsupported", fresh)
            elif not 0 <= value <= MAX_VALUE:
                observation = _observation("invalid", fresh)
            else:
                observation = _observation("available", fresh, value)
    return {
        "schema_version": SCHEMA_VERSION,
        "synthetic": True,
        "source_revision": SOURCE_REVISION,
        "interface_revision": INTERFACE_REVISION,
        "fresh": fresh,
        "observation": observation,
    }


def project_snapshot(snapshot):
    """Project one decoded zone 1 CO2 observation for read-only MCP."""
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
        "source": "zehnder-comfoairq-co2-zone1-simulation",
        "synthetic": True,
        "source_revision": SOURCE_REVISION,
        "interface_revision": INTERFACE_REVISION,
        "captured_s": snapshot["captured_s"],
        "as_of_s": snapshot["as_of_s"],
        "ttl_s": snapshot["ttl_s"],
        "observation": {
            "quality": quality,
            "value": observation["value"] if quality == "fresh" else None,
            "gateway": GATEWAY,
            "device_family": DEVICE_FAMILY,
            "table": FIELD_TABLE,
            "address": FIELD_ADDRESS,
            "name": FIELD_NAME,
            "access": FIELD_ACCESS,
            "type": FIELD_TYPE,
            "unit": FIELD_UNIT,
        },
    }


def load_zehnder_snapshot(path: Path):
    """Read a bounded synthetic fixture and return its read-only projection."""
    return project_snapshot(_read_json_file(path, MAX_FIXTURE_BYTES))
