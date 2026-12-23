//! Scene (de)serialization: dump and restore the full ECS world to disk.
//!
//! A [`SceneFile`] is a versioned, human-readable snapshot of every entity and
//! its supported components. It can be written as RON (default, diff-friendly)
//! or JSON, and read back into a fresh [`World`] with entity references
//! (parent/children) remapped to the newly-allocated handles.
//!
//! ## Versioning strategy
//!
//! Every file carries a [`SceneFile::version`]. The loader refuses to open a
//! file newer than [`CURRENT_SCENE_VERSION`] (the running engine can't know how
//! to interpret future fields) and runs [`migrate`] to upgrade older files
//! forward, one version at a time, before instantiating them. New optional
//! component fields default to `None` via `#[serde(default)]`, so additive
//! changes are backward compatible without a migration; migrations exist for
//! renames/removals/semantic changes.

use std::collections::HashSet;
use std::path::Path;

use glam::Mat4;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tpt_nova_anim::{Bone, Skeleton};
use tpt_nova_ecs::component::Component;
use tpt_nova_ecs::light::Light;
use tpt_nova_ecs::scene_graph::{Children, Parent};
use tpt_nova_ecs::transform::{Camera, GlobalTransform, Mesh, Transform};
use tpt_nova_ecs::{Entity, World};
use tpt_nova_ingest::{Collider3D, RigidBody3D};
use tpt_nova_physics::{Collider2D, RigidBody2D};

/// The scene schema version this build reads and writes.
pub const CURRENT_SCENE_VERSION: u32 = 3;

/// Errors raised while loading a scene.
#[derive(Debug, thiserror::Error)]
pub enum SceneError {
    #[error("scene version {found} is newer than supported version {supported}")]
    UnsupportedVersion { found: u32, supported: u32 },
    #[error("json error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("ron error: {0}")]
    Ron(#[from] ron::error::SpannedError),
    #[error("ron serialize error: {0}")]
    RonSer(#[from] ron::Error),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("unknown scene file extension (expected .ron or .json)")]
    UnknownExtension,
    #[error("scene failed validation: {0}")]
    Validation(String),
    #[error("mesh asset {path} changed: expected hash {expected}, found {actual}")]
    AssetChanged {
        path: String,
        expected: String,
        actual: String,
    },
}

/// A complete, versioned snapshot of an ECS world.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SceneFile {
    pub version: u32,
    pub entities: Vec<EntityRecord>,
}

/// One entity's serializable components. New component types are added as
/// `#[serde(default)]` optional fields to stay backward compatible.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct EntityRecord {
    /// The entity's original index, used only to remap parent/child references
    /// on load. Not a stable cross-session identity.
    pub id: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transform: Option<Transform>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mesh: Option<Mesh>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub camera: Option<Camera>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rigid_body: Option<RigidBody2D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub collider: Option<Collider2D>,
    /// A light attached to this entity (v2+; absent in v1 files and added by
    /// the v1→v2 migration for camera entities).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub light: Option<Light>,
    /// Parent entity, by original id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<u32>,
    /// Child entities, by original id.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<u32>,
    /// Convex-hull collider for 3D physics (v3+).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub collider_3d: Option<Collider3D>,
    /// 3D rigid body (v3+).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rigid_body_3d: Option<RigidBody3D>,
    /// Reference to an imported mesh file (v3+). The geometry is not stored here.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mesh_asset: Option<MeshAsset>,
    /// Bone hierarchy (v3+).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skeleton: Option<SkeletonRecord>,
}

/// A reference to a mesh file on disk (v3+).
///
/// The scene stores the path and a SHA-256 of the file bytes, not the geometry.
/// [`verify_mesh_asset`] checks that the file still matches the hash.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MeshAsset {
    /// Path to the source file, relative to the scene file's directory.
    pub path: String,
    /// Lowercase hex SHA-256 of the file's bytes at import time.
    pub content_hash: String,
}

impl Component for MeshAsset {}

/// A serializable bone hierarchy (v3+). Mirrors [`tpt_nova_anim::Skeleton`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SkeletonRecord {
    pub bones: Vec<BoneRecord>,
}

/// One bone in a [`SkeletonRecord`]. Matrices are column-major, 16 floats each.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BoneRecord {
    pub name: String,
    /// Index of the parent bone. It must be smaller than this bone's index.
    pub parent: Option<usize>,
    pub rest_local: [f32; 16],
    pub inverse_bind_pose: [f32; 16],
}

impl SkeletonRecord {
    pub fn from_skeleton(skeleton: &Skeleton) -> Self {
        SkeletonRecord {
            bones: skeleton
                .bones
                .iter()
                .map(|b| BoneRecord {
                    name: b.name.clone(),
                    parent: b.parent,
                    rest_local: b.rest_local.to_cols_array(),
                    inverse_bind_pose: b.inverse_bind_pose.to_cols_array(),
                })
                .collect(),
        }
    }

    pub fn to_skeleton(&self) -> Skeleton {
        Skeleton {
            bones: self
                .bones
                .iter()
                .map(|b| Bone {
                    name: b.name.clone(),
                    parent: b.parent,
                    inverse_bind_pose: Mat4::from_cols_array(&b.inverse_bind_pose),
                    rest_local: Mat4::from_cols_array(&b.rest_local),
                })
                .collect(),
        }
    }
}

/// Lowercase hex SHA-256 of `bytes`. This is the digest stored in [`MeshAsset`].
pub fn content_hash(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Check that the file behind `asset` (resolved against `base_dir`) still has the
/// hash recorded at import. Returns [`SceneError::AssetChanged`] if it differs, or
/// an I/O error if the file is missing.
pub fn verify_mesh_asset(asset: &MeshAsset, base_dir: &Path) -> Result<(), SceneError> {
    let bytes = std::fs::read(base_dir.join(&asset.path))?;
    let actual = content_hash(&bytes);
    if actual != asset.content_hash {
        return Err(SceneError::AssetChanged {
            path: asset.path.clone(),
            expected: asset.content_hash.clone(),
            actual,
        });
    }
    Ok(())
}

/// Serialization format for a scene on disk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SceneFormat {
    Ron,
    Json,
}

// ---- Dumping ------------------------------------------------------------

/// Capture the full world into a [`SceneFile`].
///
/// [`GlobalTransform`] is intentionally *not* stored: it is derived state,
/// recomputed by the scene-graph propagation system after load.
pub fn dump_world(world: &World) -> SceneFile {
    let mut entities = Vec::new();
    for e in world.entities() {
        let parent = world.get_component::<Parent>(e).map(|p| p.0.index);
        let children = world
            .get_component::<Children>(e)
            .map(|c| c.0.iter().map(|e| e.index).collect())
            .unwrap_or_default();
        entities.push(EntityRecord {
            id: e.index,
            transform: world.get_component::<Transform>(e).copied(),
            mesh: world.get_component::<Mesh>(e).copied(),
            camera: world.get_component::<Camera>(e).copied(),
            rigid_body: world.get_component::<RigidBody2D>(e).copied(),
            collider: world.get_component::<Collider2D>(e).copied(),
            light: world.get_component::<Light>(e).copied(),
            parent,
            children,
            collider_3d: world.get_component::<Collider3D>(e).cloned(),
            rigid_body_3d: world.get_component::<RigidBody3D>(e).copied(),
            mesh_asset: world.get_component::<MeshAsset>(e).cloned(),
            skeleton: world
                .get_component::<Skeleton>(e)
                .map(SkeletonRecord::from_skeleton),
        });
    }
    // Stable ordering so serialized output is deterministic.
    entities.sort_by_key(|r| r.id);
    SceneFile {
        version: CURRENT_SCENE_VERSION,
        entities,
    }
}

// ---- Loading ------------------------------------------------------------

/// Instantiate a [`SceneFile`] into a brand-new [`World`].
///
/// Runs [`migrate`] first, then spawns entities and remaps parent/child
/// references to freshly-allocated handles.
pub fn load_world(mut scene: SceneFile) -> Result<World, SceneError> {
    migrate(&mut scene)?;
    // Structural integrity: reject scenes with duplicate ids or dangling
    // parent/child links before we ever try to instantiate them.
    validate(&scene)?;

    let mut world = World::new();
    let mut remap: std::collections::HashMap<u32, Entity> = std::collections::HashMap::new();

    // First pass: spawn and record id -> new Entity.
    for record in &scene.entities {
        let e = world.spawn();
        remap.insert(record.id, e);
    }

    // Second pass: attach components + remapped relationships.
    for record in &scene.entities {
        let e = remap[&record.id];
        if let Some(t) = record.transform {
            world.add_component(e, t);
            // Give every transformed entity a GlobalTransform for propagation.
            world.add_component(e, GlobalTransform::identity());
        }
        if let Some(m) = record.mesh {
            world.add_component(e, m);
        }
        if let Some(c) = record.camera {
            world.add_component(e, c);
        }
        if let Some(rb) = record.rigid_body {
            world.add_component(e, rb);
        }
        if let Some(col) = record.collider {
            world.add_component(e, col);
        }
        if let Some(l) = record.light {
            world.add_component(e, l);
        }
        if let Some(col) = &record.collider_3d {
            world.add_component(e, col.clone());
        }
        if let Some(rb) = record.rigid_body_3d {
            world.add_component(e, rb);
        }
        if let Some(ma) = &record.mesh_asset {
            world.add_component(e, ma.clone());
        }
        if let Some(sk) = &record.skeleton {
            world.add_component(e, sk.to_skeleton());
        }
        if let Some(pid) = record.parent {
            if let Some(&pe) = remap.get(&pid) {
                world.add_component(e, Parent(pe));
            }
        }
        if !record.children.is_empty() {
            let kids: Vec<Entity> = record
                .children
                .iter()
                .filter_map(|cid| remap.get(cid).copied())
                .collect();
            world.add_component(e, Children(kids));
        }
    }

    Ok(world)
}

/// Upgrade a scene loaded from an older schema version to
/// [`CURRENT_SCENE_VERSION`], in place.
///
/// Each loop iteration applies the migration for the scene's *current* version
/// (mutating component data), then bumps the version number. Add a new arm here
/// whenever the schema changes so older saves keep loading.
pub fn migrate(scene: &mut SceneFile) -> Result<(), SceneError> {
    if scene.version > CURRENT_SCENE_VERSION {
        return Err(SceneError::UnsupportedVersion {
            found: scene.version,
            supported: CURRENT_SCENE_VERSION,
        });
    }
    while scene.version < CURRENT_SCENE_VERSION {
        if scene.version == 1 {
            migrate_v1_to_v2(scene);
        }
        if scene.version == 2 {
            migrate_v2_to_v3(scene);
        }
        // Future version bumps add their own `if scene.version == N` arm here.
        scene.version += 1;
    }
    Ok(())
}

/// v1→v2 schema migration.
///
/// Version 2 introduces an explicit [`Light`] component. In v1 a camera implied
/// the scene was lit by a default sun; to preserve that behavior after the split
/// we attach a default directional light to every entity that carried a camera.
/// Entities without a camera are left dark (as before) — the upgrade is purely
/// additive and lossless for v1 data.
fn migrate_v1_to_v2(scene: &mut SceneFile) {
    for record in &mut scene.entities {
        if record.camera.is_some() {
            record.light.get_or_insert_with(Light::default);
        }
    }
}

/// v2→v3 schema migration.
///
/// Version 3 adds optional 3D physics, mesh-asset and skeleton fields. All of them
/// are absent in v2 files, so the upgrade changes no data.
fn migrate_v2_to_v3(_scene: &mut SceneFile) {}

/// Structural validation of a scene graph before instantiation.
///
/// Catches the corruptions that raw deserialization can't: duplicated entity
/// ids and parent/child references that point at entities not present in the
/// file. A scene that fails validation would otherwise panic or build a broken
/// world, so we surface it as a [`SceneError::Validation`] instead.
pub fn validate(scene: &SceneFile) -> Result<(), SceneError> {
    let mut seen = HashSet::new();
    for r in &scene.entities {
        if !seen.insert(r.id) {
            return Err(SceneError::Validation(format!(
                "duplicate entity id {}",
                r.id
            )));
        }
    }
    let ids: HashSet<u32> = scene.entities.iter().map(|r| r.id).collect();
    for r in &scene.entities {
        if let Some(p) = r.parent {
            if !ids.contains(&p) {
                return Err(SceneError::Validation(format!(
                    "entity {} references missing parent {}",
                    r.id, p
                )));
            }
        }
        for c in &r.children {
            if !ids.contains(c) {
                return Err(SceneError::Validation(format!(
                    "entity {} references missing child {}",
                    r.id, c
                )));
            }
        }
        if let Some(asset) = &r.mesh_asset {
            if asset.path.is_empty() {
                return Err(SceneError::Validation(format!(
                    "entity {} has an empty mesh asset path",
                    r.id
                )));
            }
            if asset.content_hash.len() != 64
                || !asset.content_hash.bytes().all(|b| b.is_ascii_hexdigit())
            {
                return Err(SceneError::Validation(format!(
                    "entity {} has a malformed mesh asset hash",
                    r.id
                )));
            }
        }
        if let Some(skeleton) = &r.skeleton {
            for (i, bone) in skeleton.bones.iter().enumerate() {
                if let Some(p) = bone.parent {
                    if p >= i {
                        return Err(SceneError::Validation(format!(
                            "entity {} bone {} has parent {} that does not come before it",
                            r.id, i, p
                        )));
                    }
                }
            }
        }
    }
    Ok(())
}

// ---- String (de)serialization ------------------------------------------

pub fn to_string(scene: &SceneFile, format: SceneFormat) -> Result<String, SceneError> {
    match format {
        SceneFormat::Ron => Ok(ron::ser::to_string_pretty(
            scene,
            ron::ser::PrettyConfig::default(),
        )?),
        SceneFormat::Json => Ok(serde_json::to_string_pretty(scene)?),
    }
}

pub fn from_str(text: &str, format: SceneFormat) -> Result<SceneFile, SceneError> {
    match format {
        SceneFormat::Ron => Ok(ron::from_str(text)?),
        SceneFormat::Json => Ok(serde_json::from_str(text)?),
    }
}

// ---- File helpers -------------------------------------------------------

fn format_for_path(path: &Path) -> Result<SceneFormat, SceneError> {
    match path.extension().and_then(|e| e.to_str()) {
        Some("ron") => Ok(SceneFormat::Ron),
        Some("json") => Ok(SceneFormat::Json),
        _ => Err(SceneError::UnknownExtension),
    }
}

/// Dump `world` to a file; format is chosen by the `.ron`/`.json` extension.
pub fn save_to_file<P: AsRef<Path>>(world: &World, path: P) -> Result<(), SceneError> {
    let path = path.as_ref();
    let format = format_for_path(path)?;
    let scene = dump_world(world);
    let text = to_string(&scene, format)?;
    std::fs::write(path, text)?;
    Ok(())
}

/// Load a world from a file; format is chosen by the `.ron`/`.json` extension.
pub fn load_from_file<P: AsRef<Path>>(path: P) -> Result<World, SceneError> {
    let path = path.as_ref();
    let format = format_for_path(path)?;
    let text = std::fs::read_to_string(path)?;
    let scene = from_str(&text, format)?;
    load_world(scene)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tpt_nova_ecs::transform::{Camera, MeshKind};
    use tpt_nova_ecs::Vec3;
    use tpt_nova_physics::ColliderShape;

    fn sample_world() -> (World, Entity, Entity) {
        let mut world = World::new();
        let parent = world.spawn();
        world.add_component(
            parent,
            Transform::from_translation(Vec3::new(1.0, 2.0, 3.0)),
        );
        world.add_component(
            parent,
            Mesh {
                kind: MeshKind::Cube,
            },
        );

        let child = world.spawn();
        world.add_component(child, Transform::from_translation(Vec3::new(0.5, 0.0, 0.0)));
        world.add_component(child, RigidBody2D::dynamic());
        world.add_component(child, Collider2D::new(ColliderShape::ball(0.25)));

        world.add_component(child, Parent(parent));
        world.add_component(parent, Children(vec![child]));
        (world, parent, child)
    }

    #[test]
    fn ron_roundtrip_preserves_components_and_hierarchy() {
        let (world, _p, _c) = sample_world();
        let text = to_string(&dump_world(&world), SceneFormat::Ron).unwrap();
        let restored = load_world(from_str(&text, SceneFormat::Ron).unwrap()).unwrap();

        assert_eq!(restored.entity_count(), 2);
        // Find the entity that has a Mesh (the parent) and confirm its child link.
        let meshed = restored.query_1::<Mesh>();
        assert_eq!(meshed.len(), 1);
        let parent = meshed[0].0;
        let kids = restored.get_component::<Children>(parent).unwrap();
        assert_eq!(kids.0.len(), 1);
        let child = kids.0[0];
        let back = restored.get_component::<Parent>(child).unwrap();
        assert_eq!(back.0, parent);
        assert!(restored.get_component::<RigidBody2D>(child).is_some());
    }

    #[test]
    fn json_roundtrip_matches_ron() {
        let (world, _p, _c) = sample_world();
        let scene = dump_world(&world);
        let json = to_string(&scene, SceneFormat::Json).unwrap();
        let ron = to_string(&scene, SceneFormat::Ron).unwrap();
        let from_json = from_str(&json, SceneFormat::Json).unwrap();
        let from_ron = from_str(&ron, SceneFormat::Ron).unwrap();
        assert_eq!(from_json.entities.len(), from_ron.entities.len());
        assert_eq!(from_json.version, CURRENT_SCENE_VERSION);
    }

    #[test]
    fn rejects_future_versions() {
        let mut scene = dump_world(&World::new());
        scene.version = CURRENT_SCENE_VERSION + 1;
        match load_world(scene) {
            Err(SceneError::UnsupportedVersion { .. }) => {}
            other => panic!("expected UnsupportedVersion, got {:?}", other.map(|_| ())),
        }
    }

    #[test]
    fn file_roundtrip_by_extension() {
        let (world, _p, _c) = sample_world();
        let dir = std::env::temp_dir();
        let ron_path = dir.join("nova_scene_test.ron");
        let json_path = dir.join("nova_scene_test.json");
        save_to_file(&world, &ron_path).unwrap();
        save_to_file(&world, &json_path).unwrap();
        assert_eq!(load_from_file(&ron_path).unwrap().entity_count(), 2);
        assert_eq!(load_from_file(&json_path).unwrap().entity_count(), 2);
        let _ = std::fs::remove_file(ron_path);
        let _ = std::fs::remove_file(json_path);
    }

    #[test]
    fn migrates_older_version_forward_to_current() {
        let (world, _p, _c) = sample_world();
        let mut scene = dump_world(&world);
        assert_eq!(scene.version, CURRENT_SCENE_VERSION);
        // Pretend this file was written by an older build.
        scene.version = CURRENT_SCENE_VERSION - 1;
        let text = to_string(&scene, SceneFormat::Ron).unwrap();

        let parsed = from_str(&text, SceneFormat::Ron).unwrap();
        assert_eq!(parsed.version, CURRENT_SCENE_VERSION - 1);

        let restored = load_world(parsed).unwrap();
        assert_eq!(restored.entity_count(), 2);
        assert!(restored.query_1::<Mesh>().len() == 1);
    }

    #[test]
    fn corrupt_json_scene_is_rejected() {
        let err = from_str("{ this is not valid json", SceneFormat::Json);
        assert!(err.is_err());
    }

    #[test]
    fn corrupt_ron_scene_is_rejected() {
        let err = from_str("SceneFile(version: 1, entities: (", SceneFormat::Ron);
        assert!(err.is_err());
    }

    #[test]
    fn unknown_extension_is_rejected() {
        let dir = std::env::temp_dir();
        let path = dir.join("nova_scene_test.txt");
        let (world, _p, _c) = sample_world();
        let err = save_to_file(&world, &path);
        assert!(matches!(err, Err(SceneError::UnknownExtension)));
    }

    #[test]
    fn v1_scene_migrates_camera_to_light() {
        // A v1 file has a camera but no explicit light. The v1->v2 migration
        // must attach a default directional Light to camera entities so the
        // upgraded scene stays lit.
        let mut world = World::new();
        let cam = world.spawn();
        world.add_component(cam, Transform::default());
        world.add_component(cam, Camera::default());
        let mut scene = dump_world(&world);
        scene.version = 1; // pretend an older build wrote this
        let text = to_string(&scene, SceneFormat::Ron).unwrap();
        let restored = load_world(from_str(&text, SceneFormat::Ron).unwrap()).unwrap();
        let cams = restored.query_1::<Camera>();
        assert_eq!(cams.len(), 1);
        assert!(
            restored.get_component::<Light>(cams[0].0).is_some(),
            "v1->v2 migration should add a Light to camera entities"
        );
    }

    #[test]
    fn valid_scene_passes_validation() {
        let (world, _p, _c) = sample_world();
        assert!(validate(&dump_world(&world)).is_ok());
    }

    #[test]
    fn duplicate_entity_ids_are_rejected() {
        let scene = SceneFile {
            version: CURRENT_SCENE_VERSION,
            entities: vec![
                EntityRecord {
                    id: 1,
                    ..Default::default()
                },
                EntityRecord {
                    id: 1,
                    ..Default::default()
                },
            ],
        };
        assert!(matches!(validate(&scene), Err(SceneError::Validation(_))));
        assert!(matches!(load_world(scene), Err(SceneError::Validation(_))));
    }

    #[test]
    fn dangling_parent_reference_is_rejected() {
        let scene = SceneFile {
            version: CURRENT_SCENE_VERSION,
            entities: vec![EntityRecord {
                id: 1,
                parent: Some(99),
                ..Default::default()
            }],
        };
        assert!(matches!(validate(&scene), Err(SceneError::Validation(_))));
        assert!(matches!(load_world(scene), Err(SceneError::Validation(_))));
    }
}

#[cfg(test)]
mod v3_tests {
    use super::*;
    use tpt_nova_anim::{Bone, Skeleton};
    use tpt_nova_ingest::{BodyKind3D, Collider3D, ConvexPart, RigidBody3D};

    fn tetra() -> ConvexPart {
        ConvexPart {
            vertices: vec![
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [0.0, 1.0, 0.0],
                [0.0, 0.0, 1.0],
            ],
            indices: vec![[0, 2, 1], [0, 1, 3], [0, 3, 2], [1, 2, 3]],
        }
    }

    fn imported_world() -> World {
        let mut world = World::new();
        let e = world.spawn();
        world.add_component(e, Transform::default());
        world.add_component(
            e,
            Collider3D {
                parts: vec![tetra()],
                ..Default::default()
            },
        );
        world.add_component(
            e,
            RigidBody3D {
                kind: BodyKind3D::Fixed,
                ..Default::default()
            },
        );
        world.add_component(
            e,
            MeshAsset {
                path: "cube.glb".into(),
                content_hash: content_hash(b"cube"),
            },
        );
        let skeleton = Skeleton {
            bones: vec![
                Bone::new("root", None, Mat4::from_translation(glam::Vec3::Y)),
                Bone::new("tip", Some(0), Mat4::from_translation(glam::Vec3::X)),
            ],
        }
        .finalize();
        world.add_component(e, skeleton);
        world
    }

    #[test]
    fn v3_round_trip_keeps_3d_components_asset_and_skeleton() {
        let scene = dump_world(&imported_world());
        assert_eq!(scene.version, 3);
        let text = to_string(&scene, SceneFormat::Ron).unwrap();
        let parsed = from_str(&text, SceneFormat::Ron).unwrap();
        let world = load_world(parsed).unwrap();

        let e = world.entities()[0];
        assert_eq!(world.get_component::<Collider3D>(e).unwrap().parts.len(), 1);
        assert_eq!(
            world.get_component::<RigidBody3D>(e).unwrap().kind,
            BodyKind3D::Fixed
        );
        assert_eq!(
            world.get_component::<MeshAsset>(e).unwrap().content_hash,
            content_hash(b"cube")
        );
        let sk = world.get_component::<Skeleton>(e).unwrap();
        assert_eq!(sk.bones.len(), 2);
        assert_eq!(sk.bones[1].parent, Some(0));
        assert!(sk.bones[1]
            .rest_local
            .abs_diff_eq(Mat4::from_translation(glam::Vec3::X), 1e-6));
    }

    #[test]
    fn v2_scene_migrates_without_changing_data() {
        let mut scene = dump_world(&World::new());
        scene.version = 2;
        migrate(&mut scene).unwrap();
        assert_eq!(scene.version, CURRENT_SCENE_VERSION);
    }

    #[test]
    fn verify_mesh_asset_detects_a_changed_file() {
        let dir = std::env::temp_dir().join(format!("nova_scene_asset_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("m.bin"), b"first").unwrap();
        let asset = MeshAsset {
            path: "m.bin".into(),
            content_hash: content_hash(b"first"),
        };
        assert!(verify_mesh_asset(&asset, &dir).is_ok());

        std::fs::write(dir.join("m.bin"), b"second").unwrap();
        assert!(matches!(
            verify_mesh_asset(&asset, &dir),
            Err(SceneError::AssetChanged { .. })
        ));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn validate_rejects_forward_bone_parent_and_bad_hash() {
        let mut scene = dump_world(&imported_world());
        let sk = scene.entities[0].skeleton.as_mut().unwrap();
        sk.bones[0].parent = Some(1);
        assert!(matches!(validate(&scene), Err(SceneError::Validation(_))));

        let mut scene = dump_world(&imported_world());
        scene.entities[0].mesh_asset.as_mut().unwrap().content_hash = "not-hex".into();
        assert!(matches!(validate(&scene), Err(SceneError::Validation(_))));
    }
}
