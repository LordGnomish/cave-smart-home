"""Synthetic Zehnder ComfoAirQ/Flex decoded-value contract; no device or wire I/O.

Only official ComfoConnect PRO CO2, filter, temperature and opt-in room humidity fields are accepted.
The decoder handles already decoded integers/booleans, never Modbus bytes.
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
MIN_SHORT = -(2**15)
MAX_SHORT = 2**15 - 1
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


def _scalar_descriptor(metadata, is_flag=False, minimum=0, maximum=MAX_VALUE):
    """Return decoding semantics for one optional scalar field."""
    return {
        "metadata": metadata,
        "is_flag": is_flag,
        "minimum": minimum,
        "maximum": maximum,
    }


_CORE_FIELD = _scalar_descriptor(_EXPECTED_METADATA)


_OPTIONAL_FIELDS = {
    "filter_days_remaining": _scalar_descriptor({
        "gateway": GATEWAY,
        "device_family": DEVICE_FAMILY,
        "table": "input registers",
        "address": 0x001A,
        "name": "Filter days remaining",
        "access": "R",
        "type": "ushort",
        "unit": "days",
        "note": "warning",
    }),
    "filter_dirty": _scalar_descriptor({
        "gateway": GATEWAY,
        "device_family": DEVICE_FAMILY,
        "table": "discrete inputs",
        "address": 0x0004,
        "name": "Filter dirty",
        "access": "R",
        "type": "bool",
        "unit": None,
        "note": "alarm",
    }, is_flag=True),
    "outdoor_temperature": _scalar_descriptor({
        "gateway": GATEWAY,
        "device_family": DEVICE_FAMILY,
        "table": "input registers",
        "address": 0x000B,
        "name": "Outdoor temperature",
        "access": "R",
        "type": "short",
        "unit": "°C*10",
        "scale": "0.1°C",
    }, minimum=MIN_SHORT, maximum=MAX_SHORT),
    "room_humidity": _scalar_descriptor({
        "gateway": GATEWAY,
        "device_family": DEVICE_FAMILY,
        "table": "input registers",
        "address": 0x000D,
        "name": "Room humidity",
        "access": "R",
        "type": "byte",
        "unit": "%",
    }, minimum=0, maximum=100),
    "supply_temperature": _scalar_descriptor({
        "gateway": GATEWAY,
        "device_family": DEVICE_FAMILY,
        "table": "input registers",
        "address": 0x000C,
        "name": "Supply temperature",
        "access": "R",
        "type": "short",
        "unit": "°C*10",
        "scale": "0.1°C",
    }, minimum=MIN_SHORT, maximum=MAX_SHORT),
}


def _require(condition):
    if not condition:
        raise ValueError("invalid Zehnder snapshot")


def _metadata_supported(field, expected_metadata=_EXPECTED_METADATA):
    for key, expected in expected_metadata.items():
        value = field[key]
        if type(value) is not type(expected) or value != expected:
            return False
    return True


def _scalar_observation(metadata, quality, fresh, value=None):
    result = {
        "quality": "stale" if quality == "available" and not fresh else quality,
        "value": value if quality == "available" and fresh else None,
    }
    result.update(metadata)
    return result


def _decode_scalar(field, fresh, descriptor):
    metadata = descriptor["metadata"]
    if field is None:
        return _scalar_observation(metadata, "missing", fresh)
    _require(type(field) is dict)
    metadata_keys = set(metadata)
    _require(metadata_keys <= set(field) and set(field) <= metadata_keys | {"value"})
    if not _metadata_supported(field, metadata):
        return _scalar_observation(metadata, "unsupported", fresh)
    if "value" not in field:
        return _scalar_observation(metadata, "missing", fresh)
    value = field["value"]
    if descriptor["is_flag"]:
        if type(value) is not bool:
            return _scalar_observation(metadata, "unsupported", fresh)
    elif type(value) is not int:
        return _scalar_observation(metadata, "unsupported", fresh)
    elif not descriptor["minimum"] <= value <= descriptor["maximum"]:
        return _scalar_observation(metadata, "invalid", fresh)
    return _scalar_observation(metadata, "available", fresh, value)


def decode_snapshot(snapshot):
    """Decode bounded structured CO2, filter, temperature and opt-in room humidity values."""
    core = snapshot
    if type(snapshot) is dict:
        core = {key: value for key, value in snapshot.items()
                if key not in _OPTIONAL_FIELDS}
    fresh = validated_freshness(core, _require)

    observation = _decode_scalar(snapshot["field"], fresh, _CORE_FIELD)
    result = {
        "schema_version": SCHEMA_VERSION,
        "synthetic": True,
        "source_revision": SOURCE_REVISION,
        "interface_revision": INTERFACE_REVISION,
        "fresh": fresh,
        "observation": observation,
    }
    for key, descriptor in _OPTIONAL_FIELDS.items():
        # Newly supported field is opt-in; preserve exact legacy v1 projection.
        if key == "room_humidity" and key not in snapshot:
            continue
        result[key] = _decode_scalar(snapshot.get(key), fresh, descriptor)
    return result


def _project_scalar(observation):
    source_quality = observation["quality"]
    if source_quality == "available":
        quality = "fresh"
    elif source_quality in ("stale", "unsupported"):
        quality = source_quality
    else:
        quality = "unavailable"
    result = {
        "quality": quality,
        "value": observation["value"] if quality == "fresh" else None,
    }
    result.update({key: value for key, value in observation.items()
                   if key not in {"quality", "value"}})
    return result


def project_snapshot(snapshot):
    """Project decoded CO2, filter, temperature and opt-in room humidity observations for read-only MCP."""
    decoded = decode_snapshot(snapshot)
    observation = decoded["observation"]
    result = {
        "schema_version": SCHEMA_VERSION,
        "source": "zehnder-comfoairq-co2-zone1-simulation",
        "synthetic": True,
        "source_revision": SOURCE_REVISION,
        "interface_revision": INTERFACE_REVISION,
        "captured_s": snapshot["captured_s"],
        "as_of_s": snapshot["as_of_s"],
        "ttl_s": snapshot["ttl_s"],
        "observation": _project_scalar(observation),
    }
    for key in _OPTIONAL_FIELDS:
        if key not in decoded:
            continue
        result[key] = _project_scalar(decoded[key])
    return result


def load_zehnder_snapshot(path: Path):
    """Read a bounded synthetic fixture and return its read-only projection."""
    return project_snapshot(_read_json_file(path, MAX_FIXTURE_BYTES))
