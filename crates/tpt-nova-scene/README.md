# tpt-nova-scene

> Scene (de)serialization for TPT Nova: dump/restore the full ECS world to RON/JSON with versioned migrations

Versioned scene save/load: dump the ECS world to RON or JSON, remap entity references on restore, and run schema migrations on older files.

Part of [TPT Nova](../../README.md), the AI-native, ECS-based real-time engine.

## Format

The current schema is version `3` (`CURRENT_SCENE_VERSION`). A scene file holds one record per
entity, with the components the crate supports:

- Transforms, cameras, lights, parent/child links, and 2D physics bodies and colliders.
- 3D colliders and rigid bodies (`tpt-nova-ingest`).
- Skeletons and bones (`tpt-nova-anim`).
- A `MeshAsset` reference for an imported mesh file: its path and SHA-256 digest. `verify_mesh_asset`
  returns an error when the file no longer matches the digest, so a changed mesh cannot load silently.

Version history:

| Version | Change |
|---------|--------|
| 1 | Initial format. |
| 2 | Cameras gain a default directional `Light`. Migration `v1 → v2`. A `validate` pass rejects duplicate ids and dangling parent or child references. |
| 3 | `MeshAsset` references and the 3D collider, rigid-body, and skeleton records. Migration `v2 → v3` does nothing to the data, because the new fields default when absent. |

Files newer than the running engine are refused. Older files are migrated forward one version at a time on load.

The `tpt-nova-xtask import` command creates a scene with a `MeshAsset` reference from a `.glb`, `.gltf`, or `.obj` file.

## Workspace dependencies

- `tpt-nova-ecs`
- `tpt-nova-physics`
- `tpt-nova-anim`
- `tpt-nova-ingest`

## Testing

```sh
cargo test -p tpt-nova-scene
```

## License

Dual-licensed under either of [MIT](../../LICENSE-MIT) or [Apache-2.0](../../LICENSE-APACHE), at your option.
