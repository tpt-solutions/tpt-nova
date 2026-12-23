#!/usr/bin/env python3
"""TPT Nova MCP server: lets an MCP client (an AI assistant) observe and drive a
running engine through the same files `tpt-nova-app` and `tpt-nova-xtask agent-loop`
use.

Transport: MCP over stdio (newline-delimited JSON-RPC 2.0). Standard library only.
This is a tool script, not a crate. It is not part of the engine build and has no
release artifact.

Tools:
  read_telemetry   Return the latest `nova-telemetry.json` (the engine's world snapshot).
  list_entities    Summarize entity ids and their component names from the telemetry.
  read_control     Return the current `nova-control.json`, if any.
  write_commands   Validate a list of formal agent commands and write them as a
                   protocol-1 control file. The engine applies the file on its next poll.

Safety:
  - The control file path is fixed to the project directory. No tool takes a path.
  - Limits match the engine: a control file is at most 1 MiB and holds at most
    10,000 commands. Telemetry reads are capped at 16 MiB.
  - `write_commands` checks the shape of each command. The engine is the final
    validator: it previews every command and rejects the whole file on error, and
    the rejection shows only in the engine's log. Check `read_telemetry` after a write.

Usage:
  python tools/mcp/nova_mcp.py [--project-dir <path>]

  The project directory defaults to NOVA_PROJECT_DIR, then to the repository root.
  Register it in an MCP client as a stdio server, for example:
    {"mcpServers": {"tpt-nova": {"command": "python",
      "args": ["tools/mcp/nova_mcp.py", "--project-dir", "<project>"]}}}
"""

import json
import os
import sys
import tempfile

PROTOCOL_VERSION = "2024-11-05"  # MCP protocol revision this server speaks
ENGINE_PROTOCOL = 1  # must match tpt_nova_agent_api::PROTOCOL_VERSION
TELEMETRY_FILE = "nova-telemetry.json"
CONTROL_FILE = "nova-control.json"
MAX_TELEMETRY_BYTES = 16 << 20
MAX_CONTROL_BYTES = 1 << 20
MAX_COMMANDS = 10_000

REPO_ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))

# Ops and their required fields, from `AgentCommand` in tpt-nova-agent-api.
# Optional fields are not listed; the engine checks them.
REQUIRED_FIELDS = {
    "spawn": ["translation"],
    "despawn": ["target"],
    "set_transform": ["target"],
    "set_rotation": ["target", "rotation_euler_xyz"],
    "crop_splat": ["target", "min", "max"],
    "regenerate_splat_proxy": ["target"],
}


class ToolError(Exception):
    """A tool failed in a way the client should see as `isError: true`."""


def _check_vec3(name, value):
    if not (isinstance(value, list) and len(value) == 3):
        raise ToolError(f"{name} must be a list of 3 numbers")
    for v in value:
        if isinstance(v, bool) or not isinstance(v, (int, float)):
            raise ToolError(f"{name} must hold only numbers")


def validate_command(index, cmd):
    """Check one command's shape. Raises ToolError naming the index and the problem."""
    if not isinstance(cmd, dict):
        raise ToolError(f"command {index} must be an object")
    op = cmd.get("op")
    if op not in REQUIRED_FIELDS:
        raise ToolError(f"command {index} has unknown op {op!r}")
    for field in REQUIRED_FIELDS[op]:
        if field not in cmd:
            raise ToolError(f"command {index} ({op}) is missing `{field}`")
    if "target" in cmd:
        target = cmd["target"]
        if not (isinstance(target, dict) and set(target) in ({"Id"}, {"Name"})):
            raise ToolError(
                f'command {index}: target must be {{"Id": "e<i>#<g>"}} or {{"Name": "..."}}'
            )
    if op == "spawn":
        _check_vec3(f"command {index} translation", cmd["translation"])
    if op == "set_rotation":
        _check_vec3(f"command {index} rotation_euler_xyz", cmd["rotation_euler_xyz"])
    if op == "set_transform":
        for key in ("translation", "rotation_euler_xyz", "scale"):
            if cmd.get(key) is not None:
                _check_vec3(f"command {index} {key}", cmd[key])
    if op == "crop_splat":
        _check_vec3(f"command {index} min", cmd["min"])
        _check_vec3(f"command {index} max", cmd["max"])


def validate_commands(commands):
    if not isinstance(commands, list):
        raise ToolError("commands must be a list")
    if len(commands) > MAX_COMMANDS:
        raise ToolError(f"at most {MAX_COMMANDS} commands per file")
    for i, cmd in enumerate(commands):
        validate_command(i, cmd)


def _read_capped(path, cap):
    if not os.path.exists(path):
        return None
    size = os.path.getsize(path)
    if size > cap:
        raise ToolError(f"{os.path.basename(path)} is {size} bytes (limit {cap})")
    with open(path, encoding="utf-8") as f:
        return f.read()


def tool_read_telemetry(project_dir, _args):
    text = _read_capped(os.path.join(project_dir, TELEMETRY_FILE), MAX_TELEMETRY_BYTES)
    if text is None:
        return "no telemetry yet: start the engine in this project directory"
    return text


def tool_list_entities(project_dir, _args):
    text = _read_capped(os.path.join(project_dir, TELEMETRY_FILE), MAX_TELEMETRY_BYTES)
    if text is None:
        return "no telemetry yet: start the engine in this project directory"
    telemetry = json.loads(text)
    entities = [
        {"id": e.get("id"), "components": sorted(e.get("components", {}).keys())}
        for e in telemetry.get("entities", [])
    ]
    return json.dumps(
        {"tick": telemetry.get("tick"), "entities": entities}, indent=2
    )


def tool_read_control(project_dir, _args):
    text = _read_capped(os.path.join(project_dir, CONTROL_FILE), MAX_CONTROL_BYTES)
    if text is None:
        return "no control file"
    return text


def tool_write_commands(project_dir, args):
    commands = args.get("commands")
    if commands is None:
        raise ToolError("`commands` is required")
    validate_commands(commands)
    body = json.dumps({"protocol": ENGINE_PROTOCOL, "commands": commands}, indent=2)
    if len(body.encode("utf-8")) > MAX_CONTROL_BYTES:
        raise ToolError(f"control file would exceed {MAX_CONTROL_BYTES} bytes")
    target = os.path.join(project_dir, CONTROL_FILE)
    # Write to a temp file in the same folder, then rename, so the engine never
    # reads a half-written file.
    fd, tmp = tempfile.mkstemp(dir=project_dir, prefix=".nova-control-", suffix=".tmp")
    with os.fdopen(fd, "w", encoding="utf-8") as f:
        f.write(body)
    os.replace(tmp, target)
    return f"wrote {len(commands)} command(s) to {target}; the engine applies it on its next poll"


TOOLS = {
    "read_telemetry": (
        tool_read_telemetry,
        "Return the engine's latest telemetry snapshot (nova-telemetry.json) as JSON.",
        {"type": "object", "properties": {}},
    ),
    "list_entities": (
        tool_list_entities,
        "List entity ids and component names from the latest telemetry snapshot.",
        {"type": "object", "properties": {}},
    ),
    "read_control": (
        tool_read_control,
        "Return the current control file (nova-control.json), if one exists.",
        {"type": "object", "properties": {}},
    ),
    "write_commands": (
        tool_write_commands,
        "Validate formal agent commands and write them as a protocol-1 control file. "
        "The engine applies it on its next poll. Ops: spawn, despawn, set_transform, "
        "set_rotation, crop_splat, regenerate_splat_proxy. Targets are "
        '{"Id": "e<index>#<generation>"} or {"Name": "<name>"}. Angles are radians.',
        {
            "type": "object",
            "properties": {"commands": {"type": "array", "items": {"type": "object"}}},
            "required": ["commands"],
        },
    ),
}


def handle(message, project_dir):
    """Handle one JSON-RPC message. Returns a response dict, or None for notifications."""
    method = message.get("method")
    req_id = message.get("id")
    if req_id is None:  # notification: no response
        return None

    def ok(result):
        return {"jsonrpc": "2.0", "id": req_id, "result": result}

    def err(code, text):
        return {"jsonrpc": "2.0", "id": req_id, "error": {"code": code, "message": text}}

    if method == "initialize":
        return ok(
            {
                "protocolVersion": PROTOCOL_VERSION,
                "capabilities": {"tools": {}},
                "serverInfo": {"name": "tpt-nova", "version": "0.1.0"},
            }
        )
    if method == "ping":
        return ok({})
    if method == "tools/list":
        return ok(
            {
                "tools": [
                    {"name": name, "description": desc, "inputSchema": schema}
                    for name, (_, desc, schema) in TOOLS.items()
                ]
            }
        )
    if method == "tools/call":
        params = message.get("params") or {}
        name = params.get("name")
        args = params.get("arguments") or {}
        if name not in TOOLS:
            return err(-32602, f"unknown tool {name!r}")
        try:
            text = TOOLS[name][0](project_dir, args)
            return ok({"content": [{"type": "text", "text": text}], "isError": False})
        except (ToolError, json.JSONDecodeError, OSError) as e:
            return ok({"content": [{"type": "text", "text": str(e)}], "isError": True})
    return err(-32601, f"method not found: {method}")


def serve(stdin, stdout, project_dir):
    for line in stdin:
        line = line.strip()
        if not line:
            continue
        try:
            message = json.loads(line)
        except json.JSONDecodeError:
            response = {
                "jsonrpc": "2.0",
                "id": None,
                "error": {"code": -32700, "message": "parse error"},
            }
        else:
            response = handle(message, project_dir)
        if response is not None:
            stdout.write(json.dumps(response) + "\n")
            stdout.flush()


def project_dir_from_args(argv):
    if "--project-dir" in argv:
        i = argv.index("--project-dir")
        if i + 1 >= len(argv):
            raise SystemExit("--project-dir needs a path")
        return os.path.abspath(argv[i + 1])
    return os.path.abspath(os.environ.get("NOVA_PROJECT_DIR", REPO_ROOT))


def main():
    serve(sys.stdin, sys.stdout, project_dir_from_args(sys.argv[1:]))


if __name__ == "__main__":
    main()
