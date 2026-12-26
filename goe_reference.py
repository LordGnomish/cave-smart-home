"""Synthetic go-e local API v2 status decoder; no network or device I/O."""
from __future__ import annotations

import json
import math
import re
from pathlib import Path

from reconcile import _strict_object

MAX_FIXTURE_BYTES = 524_288
MAX_RESPONSE_KEYS = 128
MAX_SYNTHETIC_TIME_S = 2**63 - 1
SUPPORTED_MODEL = "go-eCharger Home+"
GEMINI_V4_MODEL = "go-e Charger Gemini (V4)"
SUPPORTED_FIRMWARES = ("59.4", "60.2", "60.3", "60.4")
MODEL_FIRMWARES = {
    SUPPORTED_MODEL: SUPPORTED_FIRMWARES,
    GEMINI_V4_MODEL: ("59.4",),
}
VARIANTS = {11: (11, 16), 22: (22, 32)}
CAR_STATES = {
    0: "unknown_or_error",
    1: "idle",
    2: "charging",
    3: "wait_car",
    4: "complete",
    5: "error",
}


def require(condition):
    if not condition:
        raise ValueError("invalid go-e snapshot")


def obj(value):
    require(type(value) is dict)
    return value


def integer(value, maximum=MAX_SYNTHETIC_TIME_S):
    require(type(value) is int and 0 <= value <= maximum)
    return value


def finite(value, nonnegative=False):
    require(type(value) in (int, float))
    try:
        require(math.isfinite(value))
    except OverflowError:
        raise ValueError("invalid go-e snapshot") from None
    require(not nonnegative or value >= 0)
    return value


def uint64(value):
    return integer(value, 2**64 - 1)


def current(value):
    return integer(value, 2**31 - 1)


def boolean(value):
    require(type(value) is bool)
    return value


def unavailable(unit=None):
    result = {"quality": "unavailable", "value": None}
    if unit is not None:
        result["unit"] = unit
    return result


def missing(unit=None):
    result = {"quality": "missing", "value": None}
    if unit is not None:
        result["unit"] = unit
    return result


def scalar(value, unit, validator, nullable=True):
    if value is None:
        require(nullable)
        return unavailable(unit)
    return {"quality": "available", "value": validator(value), "unit": unit}


def flag(value):
    return {"quality": "available", "value": boolean(value)}


def frequency(value):
    if value is None:
        return unavailable("Hz")
    value = finite(value, nonnegative=True)
    if value == 0:
        return {"quality": "unknown", "value": None, "unit": "Hz"}
    return {"quality": "available", "value": value, "unit": "Hz"}


def car_state(value, firmware):
    if value is None:
        return unavailable()
    integer(value, 255)
    states = dict(CAR_STATES)
    if firmware == "60.4":
        states[6] = "initializing"
    if value not in states:
        return {"quality": "unknown", "value": None, "code": value}
    return {"quality": "available", "value": states[value], "code": value}


def stale(observation):
    result = {"quality": "stale", "value": None}
    if "unit" in observation:
        result["unit"] = observation["unit"]
    return result


def decode_snapshot(snapshot):
    """Normalize a synthetic selective /api/status object at its as-of time."""
    raw = obj(snapshot)
    require(set(raw) == {"schema_version", "synthetic", "charger", "model",
                         "captured_s", "as_of_s", "ttl_s", "response"})
    require(type(raw["schema_version"]) is int and raw["schema_version"] == 1)
    require(raw["synthetic"] is True)
    require(type(raw["charger"]) is str
            and re.fullmatch(r"[a-z0-9][a-z0-9_-]{0,62}", raw["charger"]))
    require(type(raw["model"]) is str and raw["model"] in MODEL_FIRMWARES)
    for key in ("captured_s", "as_of_s", "ttl_s"):
        integer(raw[key])
    require(raw["ttl_s"] > 0 and raw["captured_s"] <= raw["as_of_s"])
    fresh = raw["as_of_s"] - raw["captured_s"] < raw["ttl_s"]

    response = obj(raw["response"])
    require(len(response) <= MAX_RESPONSE_KEYS)
    firmware = response.get("fwv")
    require(type(firmware) is str and firmware in MODEL_FIRMWARES[raw["model"]])
    variant = response.get("var")
    require(type(variant) is int and variant in VARIANTS)

    observations = {}

    def project(key, observation):
        observations[key] = observation if fresh else stale(observation)

    def optional_scalar(source_key, output_key, unit, validator, nullable=False):
        if source_key not in response:
            project(output_key, missing(unit))
        else:
            project(output_key, scalar(response[source_key], unit, validator, nullable))

    optional_scalar("eto", "total_energy", "Wh", uint64)
    optional_scalar("wh", "since_connection_energy", "Wh",
                    lambda value: finite(value, nonnegative=True))
    optional_scalar("pgrid", "grid_power", "W", finite, nullable=True)
    optional_scalar("ppv", "pv_power", "W", finite, nullable=True)
    optional_scalar("pakku", "battery_power", "W", finite, nullable=True)
    optional_scalar("acu", "allowed_charge_current", "A", current, nullable=True)
    if "cbl" in response and firmware in ("59.4", "60.2"):
        project("cable_current_limit", scalar(response["cbl"], "A", current))
    elif firmware in ("59.4", "60.2"):
        project("cable_current_limit", missing("A"))

    for source_key, output_key in (("alw", "charge_permission"),
                                   ("adi", "adapter_16a_used")):
        if source_key not in response:
            project(output_key, missing())
        else:
            project(output_key, flag(response[source_key]))

    if "fhz" not in response:
        project("grid_frequency", missing("Hz"))
    else:
        project("grid_frequency", frequency(response["fhz"]))
    if "car" not in response:
        project("charger_reported_car_state", missing())
    else:
        project("charger_reported_car_state", car_state(response["car"], firmware))

    power_kw, max_current_a = VARIANTS[variant]
    return {
        "schema_version": 1,
        "source": "go-e-local-api-v2-simulation",
        "synthetic": True,
        "charger": raw["charger"],
        "model": raw["model"],
        "firmware": firmware,
        "variant": {"nominal_power_kw": power_kw, "max_current_a": max_current_a},
        "captured_s": raw["captured_s"],
        "as_of_s": raw["as_of_s"],
        "ttl_s": raw["ttl_s"],
        "fresh": fresh,
        "observations": observations,
    }


def load_goe_snapshot(path: Path):
    """Read at most limit+1 bytes before strict UTF-8 and JSON decoding."""
    def invalid_constant(_):
        raise ValueError("invalid nonfinite JSON number")

    with path.open("rb") as stream:
        content = stream.read(MAX_FIXTURE_BYTES + 1)
    require(len(content) <= MAX_FIXTURE_BYTES)
    return decode_snapshot(json.loads(content.decode("utf-8"),
                                      object_pairs_hook=_strict_object,
                                      parse_constant=invalid_constant))
