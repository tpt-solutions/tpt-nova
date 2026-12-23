# tpt-nova-template-sprite-2d

> Starter template: a 2D physics game loop built on TPT Nova

A starting point for a 2D game. A dynamic ball falls onto a fixed ground box under the
`tpt-nova-physics` step, and the test checks that the ball comes to rest on the ground.

Part of [TPT Nova](../../README.md). This is a workspace member with `publish = false`.

## Entry points

| Function | Role |
|----------|------|
| `build_scene()` | Creates the world, the ground, and the ball. Edit this to add content. |
| `run(world, steps)` | Advances the simulation by a fixed number of steps. |
| `height(world, entity)` | Reads an entity's height, for tests and telemetry. |

## Using it as a project

1. Copy the folder out of the workspace, or keep it in place and add it as a member of your own project.
2. Replace the `workspace = true` dependencies in `Cargo.toml` with pinned versions.
3. Edit `build_scene()` and `run()` to change the content and how the simulation advances.

## Testing

```sh
cargo test -p tpt-nova-template-sprite-2d
```
