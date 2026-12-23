# tpt-nova-template-agent-sim

> Starter template: an agent loop that dry-runs, applies, records and replays command batches

An external agent proposes command batches. Each batch is dry-run first, and a batch with any
rejected command is refused whole, so nothing is half-applied. Accepted batches are recorded,
and the recorded session can be replayed later as a regression test.

Part of [TPT Nova](../../README.md). This is a workspace member with `publish = false`.

## Entry points

| Function | Role |
|----------|------|
| `propose(recorder, batch, tick)` | Dry-runs a batch. If every command passes, it applies the batch and records it at `tick`. Otherwise it changes nothing. Either way it returns the preview. |
| `demo_session()` | Runs a short session and returns its `ReplayLog`. |

The loop uses `tpt-nova-agent-api`: `preview_commands` for the dry run, `apply_commands` to
apply, and `ReplayRecorder` and `verify` to record and replay.

## Testing

```sh
cargo test -p tpt-nova-template-agent-sim
```
