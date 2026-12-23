# tpt-nova-agent-api

> Stable external-AI-agent control API for the TPT Nova engine (telemetry read + command apply loop)

Stable, versioned control API for external AI agents: a closed `AgentCommand` set (including splat commands), a `ControlChannel` that reads agent-written control files under size and count caps, and telemetry read-back.

Part of [TPT Nova](../../README.md), the AI-native, ECS-based real-time engine.

## Modules

| Module | Role |
|--------|------|
| `lib` (root) | `AgentCommand`, `ControlChannel`, `apply_command` / `apply_commands`, and the entity registry. `PROTOCOL_VERSION` is `1`. |
| `schema` | JSON Schemas for the control file and telemetry frame. Checked in under `docs/schema/`. |
| `preview` | `preview_commands`: a dry run that checks a batch with the same rules as `apply_command`, without changing the world. |
| `replay` | `ReplayRecorder` and `verify`: a recorded session is re-run from an empty world as a golden regression test. |
| `llm` | `HeuristicLlm` (offline default), and `HttpLlm` with `Provider::Ollama` or `Provider::OpenRouter`. |
| `http` | The in-house HTTP client `llm` uses. `http://` uses `TcpStream`. `https://` uses the system `curl`, with the API key on its stdin. |

## LLM configuration

`LlmSettings::from_env` reads these variables. With `NOVA_LLM_PROVIDER` unset, the
heuristic client is used.

| Variable | Meaning |
|----------|---------|
| `NOVA_LLM_PROVIDER` | `ollama` or `openrouter`. |
| `NOVA_LLM_MODEL` | Required, for example `llama3.2` or `openai/gpt-4o-mini`. |
| `NOVA_LLM_ENDPOINT` | Optional override of the provider's default endpoint. |
| `NOVA_LLM_KEY` | Required for OpenRouter. Sent as a bearer token and never logged. |

## Features

| Feature | Enables |
|---------|---------|
| `rag` | Enables the RAG-backed retrieval assistant in the `agent_fix_loop` example. Required by that example. |

The HTTP LLM clients are always compiled. There is no `llm` feature.

## Examples

```sh
cargo run -p tpt-nova-agent-api --example agent_fix_loop --features rag
cargo run -p tpt-nova-agent-api --example export_schemas   # regenerate docs/schema/
```

## Workspace dependencies

- `tpt-nova-ecs`
- `tpt-nova-telemetry`
- `tpt-nova-rag` (optional, `rag` feature)
- `tpt-nova-overlay`
- `tpt-nova-splat`

## Testing

```sh
cargo test -p tpt-nova-agent-api
```

## License

Dual-licensed under either of [MIT](../../LICENSE-MIT) or [Apache-2.0](../../LICENSE-APACHE), at your option.
