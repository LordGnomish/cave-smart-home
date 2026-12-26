"""Minimal synthetic-only stdio MCP research adapter. No sockets or actuators."""
import argparse
import json
import sys
from pathlib import Path
from goe_reference import load_goe_snapshot
from homeassistant_reference import load_homeassistant_snapshot
from hue_reference import load_hue_snapshot
from idm_reference import load_idm_snapshot
from reconcile import load_config, plan, _strict_object
from zehnder_reference import load_zehnder_snapshot

TOOLS = [
    {"name": "reconcile_preview", "description": "Dry-run synthetic desired-state reconciliation.",
     "inputSchema": {"type": "object", "properties": {}, "additionalProperties": False},
     "annotations": {"readOnlyHint": True, "destructiveHint": False, "idempotentHint": True, "openWorldHint": False}},
    {"name": "desired_state", "description": "Read configured simulation desired state (not live state).",
     "inputSchema": {"type": "object", "properties": {}, "additionalProperties": False},
     "annotations": {"readOnlyHint": True, "destructiveHint": False, "idempotentHint": True, "openWorldHint": False}},
]


MAX_STDIO_FRAME_BYTES = 65536


def _read_stdio_frame(stream):
    """Bound the actual byte read before UTF-8 decode or JSON allocation.

    Clean EOF, an unterminated final fragment, and oversize input are not valid
    frames. The caller closes quietly for each; malformed complete frames remain
    recoverable at the JSON-RPC layer. The returned payload excludes only LF so
    CRLF retains normal JSON whitespace semantics.
    """
    line = stream.readline(MAX_STDIO_FRAME_BYTES + 1)
    if not line:
        return "eof", None
    if len(line) > MAX_STDIO_FRAME_BYTES:
        return "oversize", None
    if not line.endswith(b"\n"):
        return "eof", None
    return "frame", line[:-1]


HUE_TOOL = {"name": "hue_observations", "description": "Read normalized Hue v2 synthetic observations at snapshot as-of time.",
            "inputSchema": {"type": "object", "properties": {}, "additionalProperties": False},
            "annotations": {"readOnlyHint": True, "destructiveHint": False, "idempotentHint": True, "openWorldHint": False}}
GOE_TOOL = {"name": "goe_observations", "description": "Read normalized go-e local API v2 synthetic observations at snapshot as-of time.",
            "inputSchema": {"type": "object", "properties": {}, "additionalProperties": False},
            "annotations": {"readOnlyHint": True, "destructiveHint": False, "idempotentHint": True, "openWorldHint": False}}
IDM_TOOL = {"name": "idm_observations", "description": "Read one bounded IDM Navigator synthetic telemetry projection.",
            "inputSchema": {"type": "object", "properties": {}, "additionalProperties": False},
            "annotations": {"readOnlyHint": True, "destructiveHint": False, "idempotentHint": True, "openWorldHint": False}}
ZEHNDER_TOOL = {"name": "zehnder_observations", "description": "Read one bounded Zehnder zone 1 CO2 synthetic telemetry projection.",
                "inputSchema": {"type": "object", "properties": {}, "additionalProperties": False},
                "annotations": {"readOnlyHint": True, "destructiveHint": False, "idempotentHint": True, "openWorldHint": False}}
HOME_ASSISTANT_TOOL = {"name": "homeassistant_observation", "description": "Read one bounded synthetic Home Assistant resource-status observation.",
                       "inputSchema": {"type": "object", "properties": {}, "additionalProperties": False},
                       "annotations": {"readOnlyHint": True, "destructiveHint": False, "idempotentHint": True, "openWorldHint": False}}


def validate_homeassistant_resource(config: dict, observation: dict) -> None:
    """Require the optional observation's resource in the loaded synthetic config."""
    resource_id = observation["resource_status"]["id"]
    if all(resource["id"] != resource_id for resource in config["resources"]):
        raise ValueError("unknown Home Assistant resource binding")


def response(msg: dict, config: dict, hue: dict | None = None,
             goe: dict | None = None, idm: dict | None = None,
             zehnder: dict | None = None, homeassistant: dict | None = None) -> dict | None:
    if type(msg) is not dict or msg.get("jsonrpc") != "2.0" or type(msg.get("method")) is not str:
        return {"jsonrpc": "2.0", "id": None, "error": {"code": -32600, "message": "invalid request"}}
    if "id" not in msg:
        return None
    if type(msg["id"]) not in (str, int):
        return {"jsonrpc": "2.0", "id": None, "error": {"code": -32600, "message": "invalid ID"}}
    base = {"jsonrpc": "2.0", "id": msg["id"]}
    method, params = msg.get("method"), msg.get("params", {})

    def error(code, message):
        return {**base, "error": {"code": code, "message": message}}

    if method == "initialize":
        if type(params) is not dict or params.get("protocolVersion") != "2025-11-25":
            return error(-32602, "unsupported protocol version")
        result = {"protocolVersion": "2025-11-25", "capabilities": {"tools": {}},
                  "serverInfo": {"name": "cave-smart-home-simulator", "version": "0.2.0"}}
    elif method == "ping":
        result = {}
    elif method == "tools/list":
        result = {"tools": TOOLS + ([HUE_TOOL] if hue is not None else [])
                  + ([GOE_TOOL] if goe is not None else [])
                  + ([IDM_TOOL] if idm is not None else [])
                  + ([ZEHNDER_TOOL] if zehnder is not None else [])
                  + ([HOME_ASSISTANT_TOOL] if homeassistant is not None else [])}
    elif method == "tools/call":
        if type(params) is not dict or params.get("arguments", {}) != {}:
            return error(-32602, "arguments not accepted")
        name = params.get("name")
        if name == "reconcile_preview":
            data = plan(config)
        elif name == "desired_state":
            data = {"schema_version": config["schema_version"], "generation": config["generation"],
                    "resources": [{k: r[k] for k in ("id", "domain", "owner", "desired")} for r in config["resources"]]}
        elif name == "hue_observations" and hue is not None:
            data = hue
        elif name == "goe_observations" and goe is not None:
            data = goe
        elif name == "idm_observations" and idm is not None:
            data = idm
        elif name == "zehnder_observations" and zehnder is not None:
            data = zehnder
        elif name == "homeassistant_observation" and homeassistant is not None:
            data = homeassistant
        else:
            return error(-32601, "tool unavailable")
        result = {"content": [{"type": "text", "text": json.dumps(data, sort_keys=True)}]}
        if type(data) is dict:
            result["structuredContent"] = data
    else:
        return error(-32601, "method unavailable")
    return {**base, "result": result}


def main():
    parser = argparse.ArgumentParser(description="cave-smart-home read-only simulation MCP")
    parser.add_argument("--config", type=Path, required=True, help="external versioned JSON simulation snapshot")
    parser.add_argument("--hue-snapshot", type=Path, help="optional synthetic Hue v2 resource collection")
    parser.add_argument("--goe-snapshot", type=Path, help="optional synthetic go-e local API v2 status object")
    parser.add_argument("--idm-snapshot", type=Path, help="optional synthetic IDM Navigator decoded-value snapshot")
    parser.add_argument("--zehnder-snapshot", type=Path, help="optional synthetic Zehnder zone 1 CO2 decoded-value snapshot")
    parser.add_argument("--homeassistant-snapshot", type=Path, help="optional synthetic Home Assistant state observation snapshot")
    args = parser.parse_args()
    try:
        config = load_config(args.config)
        hue = load_hue_snapshot(args.hue_snapshot) if args.hue_snapshot is not None else None
        goe = load_goe_snapshot(args.goe_snapshot) if args.goe_snapshot is not None else None
        idm = load_idm_snapshot(args.idm_snapshot) if args.idm_snapshot is not None else None
        zehnder = load_zehnder_snapshot(args.zehnder_snapshot) if args.zehnder_snapshot is not None else None
        homeassistant = load_homeassistant_snapshot(args.homeassistant_snapshot) if args.homeassistant_snapshot is not None else None
        if homeassistant is not None:
            validate_homeassistant_resource(config, homeassistant)
    except (OSError, ValueError, UnicodeError, AttributeError, KeyError, TypeError, RecursionError):
        parser.exit(2, "cave-smart-home: invalid or unreadable configuration\n")
    initialized = ready = False
    def reject_constant(_):
        raise ValueError("nonfinite value")
    while True:
        status, line = _read_stdio_frame(sys.stdin.buffer)
        if status != "frame":
            break
        try:
            msg = json.loads(line.decode("utf-8"), object_pairs_hook=_strict_object,
                            parse_constant=reject_constant)
            if (type(msg) is dict and msg.get("jsonrpc") == "2.0"
                    and type(msg.get("method")) is str
                    and ("id" not in msg or type(msg["id"]) in (str, int))):
                method = msg.get("method")
                if "id" not in msg and method == "notifications/initialized" and initialized:
                    ready = True
                    continue
                if method in ("tools/list", "tools/call") and not ready and "id" in msg:
                    reply = {"jsonrpc": "2.0", "id": msg["id"], "error": {"code": -32000, "message": "initialize first"}}
                elif method == "initialize" and initialized and "id" in msg:
                    reply = {"jsonrpc": "2.0", "id": msg["id"], "error": {"code": -32600, "message": "already initialized"}}
                else:
                    reply = response(msg, config, hue, goe, idm, zehnder, homeassistant)
                    if method == "initialize" and reply is not None and "result" in reply:
                        initialized = True
            else:
                reply = response(msg, config, hue, goe, idm, zehnder, homeassistant)
        except (ValueError, KeyError, TypeError, RecursionError):
            reply = {"jsonrpc": "2.0", "id": None, "error": {"code": -32700, "message": "invalid input"}}
        if reply is not None:
            print(json.dumps(reply, separators=(",", ":")), flush=True)


if __name__ == "__main__":
    main()
