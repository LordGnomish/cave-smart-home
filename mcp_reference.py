"""Minimal synthetic-only stdio MCP research adapter. No sockets or actuators."""
import argparse
import json
import sys
from reconcile import config_argument, plan

TOOLS = [
    {"name": "reconcile_preview", "description": "Dry-run synthetic desired-state reconciliation.",
     "inputSchema": {"type": "object", "properties": {}, "additionalProperties": False},
     "annotations": {"readOnlyHint": True, "destructiveHint": False, "idempotentHint": True, "openWorldHint": False}},
    {"name": "desired_state", "description": "Read configured simulation desired state (not live state).",
     "inputSchema": {"type": "object", "properties": {}, "additionalProperties": False},
     "annotations": {"readOnlyHint": True, "destructiveHint": False, "idempotentHint": True, "openWorldHint": False}},
]


def response(msg: dict, config: dict) -> dict | None:
    if type(msg) is not dict or msg.get("jsonrpc") != "2.0":
        return {"jsonrpc": "2.0", "id": None, "error": {"code": -32600, "message": "invalid request"}}
    if "id" not in msg:
        return None
    base = {"jsonrpc": "2.0", "id": msg["id"]}
    method, params = msg.get("method"), msg.get("params", {})

    def error(code, message):
        return {**base, "error": {"code": code, "message": message}}

    if method == "initialize":
        if type(params) is not dict or params.get("protocolVersion") != "2025-11-25":
            return error(-32602, "unsupported protocol version")
        result = {"protocolVersion": "2025-11-25", "capabilities": {"tools": {}},
                  "serverInfo": {"name": "cave-smart-home-simulator", "version": "0.1.0"}}
    elif method == "ping":
        result = {}
    elif method == "tools/list":
        result = {"tools": TOOLS}
    elif method == "tools/call":
        if type(params) is not dict or params.get("arguments", {}) != {}:
            return error(-32602, "arguments not accepted")
        name = params.get("name")
        if name == "reconcile_preview":
            data = plan(config)
        elif name == "desired_state":
            data = {"schema_version": config["schema_version"], "generation": config["generation"],
                    "resources": [{k: r[k] for k in ("id", "domain", "owner", "desired")} for r in config["resources"]]}
        else:
            return error(-32601, "tool unavailable")
        result = {"content": [{"type": "text", "text": json.dumps(data, sort_keys=True)}]}
    else:
        return error(-32601, "method unavailable")
    return {**base, "result": result}


def main():
    config = config_argument(argparse.ArgumentParser(description="cave-smart-home read-only simulation MCP"))
    for line in sys.stdin:
        if len(line) > 65536:
            continue
        try:
            msg = json.loads(line)
            reply = response(msg, config)
        except (ValueError, KeyError, TypeError):
            reply = {"jsonrpc": "2.0", "id": None, "error": {"code": -32700, "message": "invalid input"}}
        if reply is not None:
            print(json.dumps(reply, separators=(",", ":")), flush=True)


if __name__ == "__main__":
    main()
