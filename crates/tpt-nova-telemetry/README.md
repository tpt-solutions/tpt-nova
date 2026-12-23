# tpt-nova-telemetry

> Structured JSON/MessagePack telemetry for TPT Nova's AI-observable engine state

Structured JSON and MessagePack telemetry of ECS state, emitted so external AI agents can observe the engine and close the self-debugging loop.

Part of [TPT Nova](../../README.md), the AI-native, ECS-based real-time engine.

## Schema

The telemetry frame types derive `schemars::JsonSchema`. The checked-in schema
(`docs/schema/telemetry-frame.schema.json`) is generated from them by
`cargo run -p tpt-nova-agent-api --example export_schemas`, so agents can validate the frames they read.

## Workspace dependencies

- `tpt-nova-ecs`
- `tpt-nova-physics`

## Testing

```sh
cargo test -p tpt-nova-telemetry
```

## License

Dual-licensed under either of [MIT](../../LICENSE-MIT) or [Apache-2.0](../../LICENSE-APACHE), at your option.
