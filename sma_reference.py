"""Generic synthetic SMA/SunSpec 701 telemetry decoder; no device I/O."""
from __future__ import annotations

import json
import re
from decimal import Decimal, localcontext
from pathlib import Path

from reconcile import _check_nesting, _strict_object

MAX_FIXTURE_BYTES = 65_536
MAX_SYNTHETIC_TIME_S = 2**63 - 1
MODEL_ID = 701
MODEL_LENGTH = 153
UNIT_ID = 126

OFFSETS = {
    "ID": 0,
    "L": 1,
    "St": 3,
    "W": 10,
    "A": 14,
    "Hz": 17,
    "TotWhInj": 19,
    "TotWhAbs": 23,
    "A_SF": 113,
    "Hz_SF": 115,
    "W_SF": 116,
    "TotWh_SF": 120,
}
TYPES = {
    "ID": "uint16",
    "L": "uint16",
    "St": "enum16",
    "W": "int16",
    "A": "int16",
    "Hz": "uint32",
    "TotWhInj": "uint64",
    "TotWhAbs": "uint64",
    "A_SF": "sunssf",
    "Hz_SF": "sunssf",
    "W_SF": "sunssf",
    "TotWh_SF": "sunssf",
}
RANGES = {
    "int16": (-32768, 32767),
    "uint16": (0, 65535),
    "enum16": (0, 65535),
    "uint32": (0, 2**32 - 1),
    "uint64": (0, 2**64 - 1),
}
NOT_IMPLEMENTED = {
    "int16": -32768,
    "enum16": 65535,
    "uint32": 2**32 - 1,
    "uint64": 2**64 - 1,
}
NUMERIC = (
    ("W", "active_power", "W_SF", "W"),
    ("A", "ac_current", "A_SF", "A"),
    ("Hz", "frequency", "Hz_SF", "Hz"),
    ("TotWhInj", "energy_injected", "TotWh_SF", "Wh"),
    ("TotWhAbs", "energy_absorbed", "TotWh_SF", "Wh"),
)
MAX_POINTS = len(OFFSETS)


def require(condition):
    if not condition:
        raise ValueError("invalid SMA SunSpec snapshot")


def integer(value, minimum, maximum):
    require(type(value) is int and minimum <= value <= maximum)
    return value


def missing(offset, unit=None, scale_offset=None):
    result = {"quality": "missing", "value": None, "offset": offset}
    if unit is not None:
        result["unit"] = unit
    if scale_offset is not None:
        result["scale_offset"] = scale_offset
    return result


def unavailable(offset, unit=None, scale_offset=None):
    return {**missing(offset, unit, scale_offset), "quality": "unavailable"}


def stale(observation):
    result = {"quality": "stale", "value": None, "offset": observation["offset"]}
    if "unit" in observation:
        result["unit"] = observation["unit"]
    if "scale_offset" in observation:
        result["scale_offset"] = observation["scale_offset"]
    return result


def scaled_decimal(raw, scale_factor):
    """Return exact canonical decimal text; never construct a binary float."""
    with localcontext() as context:
        # uint64 has at most 20 digits and scale <= 10 adds at most 10 more.
        context.prec = 40
        scaled = Decimal(raw).scaleb(scale_factor)
    text = format(scaled, "f")
    if "." in text:
        text = text.rstrip("0").rstrip(".")
    return "0" if text in ("", "-0") else text


def decode_snapshot(snapshot):
    """Decode synthetic model-relative point values, never Modbus wire data."""
    require(type(snapshot) is dict)
    require(set(snapshot) == {"schema_version", "synthetic", "device", "unit_id",
                              "captured_s", "as_of_s", "ttl_s", "points"})
    require(type(snapshot["schema_version"]) is int and snapshot["schema_version"] == 1)
    require(snapshot["synthetic"] is True)
    require(type(snapshot["device"]) is str
            and re.fullmatch(r"[a-z0-9][a-z0-9_-]{0,62}", snapshot["device"]))
    require(type(snapshot["unit_id"]) is int and snapshot["unit_id"] == UNIT_ID)
    for key in ("captured_s", "as_of_s", "ttl_s"):
        integer(snapshot[key], 0, MAX_SYNTHETIC_TIME_S)
    require(snapshot["ttl_s"] > 0 and snapshot["captured_s"] <= snapshot["as_of_s"])
    fresh = snapshot["as_of_s"] - snapshot["captured_s"] < snapshot["ttl_s"]

    points = snapshot["points"]
    require(type(points) is list and len(points) <= MAX_POINTS)
    values = {}
    used_offsets = set()
    for point in points:
        require(type(point) is dict and set(point) == {"name", "offset", "value"})
        name = point["name"]
        require(type(name) is str and name in OFFSETS and name not in values)
        require(type(point["offset"]) is int and point["offset"] == OFFSETS[name])
        require(point["offset"] not in used_offsets)
        kind = TYPES[name]
        if kind == "sunssf":
            value = point["value"]
            require(type(value) is int and (value == -32768 or -10 <= value <= 10))
        else:
            minimum, maximum = RANGES[kind]
            value = integer(point["value"], minimum, maximum)
        values[name] = value
        used_offsets.add(point["offset"])
    require(values.get("ID") == MODEL_ID and values.get("L") == MODEL_LENGTH)

    observations = {}

    def project(name, observation):
        observations[name] = observation if fresh else stale(observation)

    if "St" not in values:
        project("operating_state", missing(OFFSETS["St"]))
    elif values["St"] == NOT_IMPLEMENTED["enum16"]:
        project("operating_state", unavailable(OFFSETS["St"]))
    elif values["St"] in (0, 1):
        project("operating_state", {"quality": "available",
                                    "value": ("off", "on")[values["St"]],
                                    "code": values["St"], "offset": OFFSETS["St"]})
    else:
        project("operating_state", {"quality": "unknown", "value": None,
                                    "code": values["St"], "offset": OFFSETS["St"]})

    for source, output, scale, unit in NUMERIC:
        offset, scale_offset = OFFSETS[source], OFFSETS[scale]
        if source not in values or scale not in values:
            project(output, missing(offset, unit, scale_offset))
            continue
        raw = values[source]
        scale_factor = values[scale]
        if raw == NOT_IMPLEMENTED[TYPES[source]] or scale_factor == -32768:
            project(output, unavailable(offset, unit, scale_offset))
            continue
        project(output, {"quality": "available", "value": scaled_decimal(raw, scale_factor),
                         "unit": unit, "raw": str(raw), "scale_factor": scale_factor,
                         "offset": offset, "scale_offset": scale_offset})

    return {
        "schema_version": 1,
        "source": "sma-sunspec-701-generic-simulation",
        "synthetic": True,
        "device": snapshot["device"],
        "unit_id": UNIT_ID,
        "model_id": MODEL_ID,
        "model_length": MODEL_LENGTH,
        "captured_s": snapshot["captured_s"],
        "as_of_s": snapshot["as_of_s"],
        "ttl_s": snapshot["ttl_s"],
        "fresh": fresh,
        "observations": observations,
    }


def load_sma_snapshot(path: Path):
    """Bound the actual read before strict UTF-8 and JSON decoding."""
    def invalid_constant(_):
        raise ValueError("invalid nonfinite JSON number")

    with path.open("rb") as stream:
        content = stream.read(MAX_FIXTURE_BYTES + 1)
    require(len(content) <= MAX_FIXTURE_BYTES)
    _check_nesting(content)
    return decode_snapshot(json.loads(content.decode("utf-8"),
                                      object_pairs_hook=_strict_object,
                                      parse_constant=invalid_constant))
