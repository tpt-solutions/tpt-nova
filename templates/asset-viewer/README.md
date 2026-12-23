# tpt-nova-template-asset-viewer

> Starter template: ingest a `.glb` or `.obj` and report its bounds, collider parts and rig

Ingests a mesh file with `tpt-nova-ingest` and reports what the engine derives from it: the
bounds, the convex collider parts, and the auto-rig bones. A malformed file returns an error
rather than panicking; a unit test checks this against `tests/fixtures/not-a-mesh.glb`.

Part of [TPT Nova](../../README.md). This is a workspace member with `publish = false`.

## Entry point

`summarize(path)` returns an `AssetSummary`, or an `IngestError` if the file cannot be read as
a mesh. Replace it with a viewer, or feed its result into a scene (`tpt-nova-scene`'s `MeshAsset`
reference, or `cargo run -p tpt-nova-xtask -- import <file>`).

## Testing

```sh
cargo test -p tpt-nova-template-asset-viewer
```
