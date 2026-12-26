"""Research decoder for synthetic Hue CLIP v2 collection snapshots; no network I/O."""
from __future__ import annotations

import json
import math
import re
from pathlib import Path
from uuid import UUID

from reconcile import _read_json_file

MAX_FIXTURE_BYTES = 524_288
MAX_RESOURCES = 1024

STATUSES = {"connected", "disconnected", "connectivity_issue", "unidirectional_incoming"}


def require(condition):
    if not condition:
        raise ValueError("invalid Hue snapshot")


def obj(value):
    require(type(value) is dict)
    return value


def array(value):
    require(type(value) is list)
    return value


def ident(value):
    require(type(value) is str)
    try:
        require(str(UUID(value)) == value)
    except ValueError:
        raise ValueError("invalid Hue resource id") from None
    return value


def ref(value, types):
    value = obj(value)
    require(type(value.get("rtype")) is str and value["rtype"] in types)
    return value["rtype"], ident(value.get("rid"))


def finite_number(value):
    return type(value) in (float, int) and 0 <= value <= 100 and math.isfinite(value)


def integer(value):
    return type(value) is int and value >= 0


def decode_snapshot(snapshot):
    """Return normalized observations at the explicit simulation as-of time."""
    raw = obj(snapshot)
    require(set(raw) == {"schema_version", "synthetic", "bridge", "captured_s", "as_of_s", "ttl_s", "response"})
    require(type(raw["schema_version"]) is int and raw["schema_version"] == 1 and raw["synthetic"] is True)
    bridge = raw["bridge"]
    require(type(bridge) is str and re.fullmatch(r"[a-z0-9][a-z0-9_-]{0,62}", bridge))
    require(all(integer(raw[k]) for k in ("captured_s", "as_of_s", "ttl_s")) and raw["ttl_s"] > 0)
    require(raw["captured_s"] <= raw["as_of_s"])
    fresh = raw["as_of_s"] - raw["captured_s"] < raw["ttl_s"]
    envelope = obj(raw["response"])
    require("errors" in envelope and not array(envelope["errors"]))
    entries = array(envelope.get("data"))
    require(len(entries) <= MAX_RESOURCES)
    resources = {}
    connections = {}
    for entry in entries:
        entry = obj(entry)
        kind, rid = entry.get("type"), ident(entry.get("id"))
        require(type(kind) is str and rid not in resources)
        resources[rid] = entry
        if kind == "zigbee_connectivity":
            _, device = ref(entry.get("owner"), {"device"})
            status = entry.get("status")
            require(type(status) is str and status in STATUSES and device not in connections)
            connections[device] = status

    def device_availability(device):
        if not fresh:
            return "stale"
        if resources.get(device, {}).get("type") != "device":
            return "unknown"
        status = connections.get(device)
        if status == "connected":
            return "available"
        if status in {"disconnected", "connectivity_issue", "unidirectional_incoming"}:
            return "unavailable"
        return "unknown"

    entities = []
    lights_by_device = {}
    for rid, entry in resources.items():
        kind = entry["type"]
        if kind != "light":
            continue
        _, device = ref(entry.get("owner"), {"device"})
        lights_by_device.setdefault(device, []).append(rid)
    def light_state(entry):
        on = obj(entry.get("on")).get("on")
        require(type(on) is bool)
        caps = ["on"]
        state = {"on": on}
        if "dimming" in entry:
            brightness = obj(entry["dimming"]).get("brightness")
            require(finite_number(brightness))
            caps.append("dimming")
            state["brightness_percent"] = brightness
        # Color/temperature, scene execution and writes intentionally excluded.
        return caps, state

    def members(entry):
        children = array(entry.get("children"))
        require(len(children) <= MAX_RESOURCES)
        refs = [ref(r, {"device", "light"}) for r in children]
        require(len(refs) == len(set(refs)))
        members, complete = set(), bool(refs)
        for kind, rid in refs:
            if kind == "light" and resources.get(rid, {}).get("type") == "light":
                members.add(rid)
            elif kind == "device" and rid in lights_by_device:
                members.update(lights_by_device[rid])
            else:
                complete = False
        return sorted(members), complete

    def scoped_availability(entry):
        if not fresh:
            return "stale"
        lights, complete = members(entry)
        values = [device_availability(ref(resources[rid].get("owner"), {"device"})[1]) for rid in lights]
        if "unavailable" in values:
            return "unavailable"
        if complete and values and all(v == "available" for v in values):
            return "available"
        return "unknown"

    for rid, entry in resources.items():
        kind = entry["type"]
        if kind not in {"light", "grouped_light", "room", "zone"}:
            continue
        result = {"id": f"hue:{bridge}:{rid}", "type": kind, "fresh": fresh,
                  "captured_s": raw["captured_s"]}
        if kind in {"room", "zone"}:
            lights, _ = members(entry)
            result.update({"capabilities": ["membership"], "members": [f"hue:{bridge}:{x}" for x in lights],
                           "availability": scoped_availability(entry)})
        else:
            caps, state = light_state(entry)
            if kind == "light":
                _, device = ref(entry.get("owner"), {"device"})
                availability = device_availability(device)
            else:
                parent_type, parent = ref(entry.get("owner"), {"room", "zone", "bridge_home"})
                container = resources.get(parent)
                availability = "stale" if not fresh else "unknown"
                if parent_type in {"room", "zone"} and container is not None and container["type"] == parent_type:
                    availability = scoped_availability(container)
            result.update({"capabilities": caps, "availability": availability,
                           "state": state if availability == "available" else None})
        entities.append(result)
    return {"schema_version": 1, "source": "hue-v2-simulation", "synthetic": True, "bridge": bridge,
            "as_of_s": raw["as_of_s"], "ttl_s": raw["ttl_s"],
            "entities": sorted(entities, key=lambda e: e["id"])}


def _decode_json_bytes(content: bytes) -> str:
    """Match the established json.loads byte-decoding contract exactly."""
    return content.decode(json.detect_encoding(content), "surrogatepass")


def load_hue_snapshot(path: Path):
    """Use shared admission while preserving json.loads byte encodings."""
    try:
        snapshot = _read_json_file(
            path, MAX_FIXTURE_BYTES, decode_bytes=_decode_json_bytes)
    except ValueError as error:
        if str(error) in {
                "configuration is not a regular file",
                "configuration exceeds 524288-byte size bound",
                "configuration exceeds nesting bound"}:
            raise ValueError("invalid Hue snapshot") from None
        raise
    return decode_snapshot(snapshot)
