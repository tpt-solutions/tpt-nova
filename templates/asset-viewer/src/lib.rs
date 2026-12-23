//! Asset-viewer starter. Ingest a `.glb` or `.obj` file and report what the engine
//! derives from it: bounds, convex collider parts, and auto-rig bones.
//!
//! Replace [`summarize`] with a viewer, or feed its result into a scene. Ingest errors
//! come back as `Err`, so a bad file never panics the host.

use std::path::Path;

use tpt_nova_ingest::{ingest, IngestError};

/// What the engine derived from one asset.
#[derive(Debug, Clone, PartialEq)]
pub struct AssetSummary {
    pub vertices: usize,
    pub collider_parts: usize,
    pub bones: usize,
    pub bounds_min: [f32; 3],
    pub bounds_max: [f32; 3],
}

/// Ingest the asset at `path` and summarize it.
pub fn summarize(path: &Path) -> Result<AssetSummary, IngestError> {
    let result = ingest(path)?;
    Ok(AssetSummary {
        vertices: result.meshes.iter().map(|m| m.vertices.len()).sum(),
        collider_parts: result.convex_parts.len(),
        bones: result.skeleton.bones.len(),
        bounds_min: result.bounds.min.to_array(),
        bounds_max: result.bounds.max.to_array(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn repo_asset(name: &str) -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../assets")
            .join(name)
    }

    #[test]
    fn shipped_cube_produces_geometry_and_colliders() {
        let s = summarize(&repo_asset("cube.glb")).expect("shipped cube ingests");
        assert!(s.vertices > 0, "cube has vertices");
        assert!(
            s.collider_parts >= 1,
            "cube yields at least one collider part"
        );
        for axis in 0..3 {
            assert!(
                s.bounds_min[axis] < s.bounds_max[axis],
                "bounds are non-degenerate"
            );
        }
    }

    #[test]
    fn malformed_file_is_an_error_not_a_panic() {
        let fixture =
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/not-a-mesh.glb");
        assert!(summarize(&fixture).is_err());
    }
}
