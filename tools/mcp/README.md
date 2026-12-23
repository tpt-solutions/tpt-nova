# TPT Nova MCP server

`nova_mcp.py` exposes a running engine to MCP clients (AI assistants) through the same files
the engine already watches. It is a stdio server written in Python with the standard library only.
It is a tool script, not a crate, so it is outside the engine build and has no release artifact.

## Tools

| Tool | What it does |
| --- | --- |
| `read_telemetry` | Returns the latest `nova-telemetry.json` snapshot. |
| `list_entities` | Lists entity ids and component names from the snapshot. |
| `read_control` | Returns the current `nova-control.json`. |
| `write_commands` | Checks each formal agent command's shape, then writes a protocol-1 control file atomically. |

The commands use the formal protocol in `docs/AGENT_PROTOCOL.md`. Targets are
`{"Id": "e<index>#<generation>"}` or `{"Name": "..."}`.

## Limits and safety

- No tool takes a path. The control file is always `<project>/nova-control.json`.
- Caps match the engine: control file ≤ 1 MiB, ≤ 10,000 commands, telemetry read ≤ 16 MiB.
- `write_commands` checks shape only. The engine is the final validator. It previews every command
  and rejects the whole file on error. That rejection appears in the engine's log, not in the MCP
  result. After a write, call `read_telemetry` to see the effect.

## Run

```sh
python tools/mcp/nova_mcp.py --project-dir <project>
```

`--project-dir` defaults to `NOVA_PROJECT_DIR`, then to the repository root. Start the engine in
the same project directory (`cargo run -p tpt-nova-app -- --project-dir <project>`), or use the
headless loop (`cargo run -p tpt-nova-xtask -- agent-loop --dir <project>`).

Client configuration (for example Claude Code's `.mcp.json`):

```json
{
  "mcpServers": {
    "tpt-nova": {
      "command": "python",
      "args": ["tools/mcp/nova_mcp.py", "--project-dir", "<project>"]
    }
  }
}
```

## Test

```sh
cd tools/mcp && python -m unittest test_nova_mcp
```
