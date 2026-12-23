//! `tpt-nova-xtask` — a small developer-task runner for the TPT Nova workspace.
//!
//! Invoked via `cargo run -p tpt-nova-xtask -- <subcommand>`. These are build/developer helpers
//! that do not belong inside the engine crates themselves.

use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

use tpt_nova_agent_api::ControlChannel;
use tpt_nova_ecs::transform::Transform;
use tpt_nova_ecs::World;
use tpt_nova_ingest::{BodyKind3D, Collider3D, RigidBody3D};
use tpt_nova_scene::MeshAsset;
use tpt_nova_telemetry::{FileSink, TelemetryEmitter};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();

    match args.first().map(String::as_str) {
        Some("doctor") => doctor(),
        Some("agent-loop") => agent_loop(&args[1..]),
        Some("import") => import(&args[1..]),
        Some("help") | None => {
            print_help();
            ExitCode::SUCCESS
        }
        Some(other) => {
            eprintln!("error: unknown subcommand `{other}`");
            print_help();
            ExitCode::FAILURE
        }
    }
}

fn print_help() {
    println!("TPT Nova xtask — developer task runner");
    println!();
    println!("USAGE:");
    println!("    cargo run -p tpt-nova-xtask -- <SUBCOMMAND>");
    println!();
    println!("SUBCOMMANDS:");
    println!("    doctor    Print a pre-flight readiness report");
    println!("    agent-loop [--dir <path>] [--ticks <n>] [--interval-ms <ms>]");
    println!("              Run the agent control loop headless (no window, no GPU)");
    println!("    import <file> [--out <scene.ron|scene.json>]");
    println!("              Ingest a .glb/.gltf/.obj into a scene: a mesh reference (path and");
    println!("              SHA-256), a convex collider, a fixed rigid body and the auto-rigged");
    println!("              skeleton. Default output: <file>.scene.ron. The mesh path is stored");
    println!("              relative to the output file, so the output must sit in the asset's");
    println!("              folder or one of its parents.");
    println!("    help      Print this help");
}

/// Walk upward from the crate's manifest dir to locate the workspace root
/// (the directory holding a `Cargo.toml` that declares `[workspace]`).
fn workspace_root() -> PathBuf {
    let mut dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    loop {
        let manifest = dir.join("Cargo.toml");
        if let Ok(contents) = std::fs::read_to_string(&manifest) {
            if contents.contains("[workspace]") {
                return dir;
            }
        }
        if !dir.pop() {
            // Fall back to two levels up from crates/tpt-nova-xtask.
            return PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .parent()
                .and_then(|p| p.parent())
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")));
        }
    }
}

/// Static, dependency-light readiness check before someone runs
/// `cargo run -p tpt-nova-app` (which needs a real GPU + drivers).
fn doctor() -> ExitCode {
    println!("TPT Nova — developer readiness (doctor)");
    println!("=========================================");
    println!();
    println!(
        "NOTE: This is a STATIC readiness checklist, not a live GPU probe. \
         It cannot detect a GPU without initializing a wgpu adapter (which \
         needs a window/driver). Verify your drivers separately if needed."
    );
    println!();

    let os = std::env::consts::OS;
    println!("Target OS:        {os}");
    println!("Target arch:      {}", std::env::consts::ARCH);
    println!("Cargo target OS:  {}", std::env::consts::OS);

    // Best-effort backend recommendation per OS.
    let recommended = match os {
        "linux" => "Vulkan (preferred on most Linux distros; OpenGL fallback available)",
        "windows" => "Vulkan or DX12 (wgpu's default D3D12 backend)",
        "macos" => "Metal (wgpu's only backend on macOS)",
        _ => "see wgpu docs for backend support on this platform",
    };
    println!("Recommended GPU backend for {os}: {recommended}");
    println!(
        "Env signals: VK_ICD_FILENAMES={}, DXVK=unspecified, LIBGL=unspecified",
        std::env::var("VK_ICD_FILENAMES").unwrap_or_else(|_| "<unset>".into())
    );
    println!("Action: ensure the matching graphics drivers are installed and up to date.");
    println!();

    // Sample asset check — required by the `ingest_demo` zero-config path.
    let root = workspace_root();
    let assets_dir = root.join("assets");
    let required = ["cube.glb", "sample.splat"];
    println!("Sample assets (required by ingest_demo):");
    let mut missing = Vec::new();
    for name in required {
        let path = assets_dir.join(name);
        match path.try_exists() {
            Ok(true) => println!("    [ok]      {name}"),
            _ => {
                println!("    [MISSING] {name}  ({})", path.display());
                missing.push(name);
            }
        }
    }
    if !missing.is_empty() {
        println!();
        println!(
            "Some required sample assets are missing. Regenerate them with: \
             cargo run -p tpt-nova-ingest --example gen_sample_assets"
        );
    }
    println!();

    // NOVA_SEED note.
    match std::env::var("NOVA_SEED") {
        Ok(seed) => println!("NOVA_SEED: set (deterministic RNG seed = {seed})"),
        Err(_) => println!(
            "NOVA_SEED: unset (engine will use its default seeded RNG; set for reproducible runs)"
        ),
    }
    println!();

    println!("Readiness report complete.");
    if missing.is_empty() {
        println!("Status: READY (informational — verify GPU drivers before running tpt-nova-app).");
        ExitCode::SUCCESS
    } else {
        println!(
            "Status: NOT READY — {} required asset(s) missing. \
             tpt-nova-app / ingest_demo may fail to start without them.",
            missing.len()
        );
        // Hard requirement: assets missing => non-zero exit.
        ExitCode::FAILURE
    }
}

/// Run the agent control loop without a window: poll `nova-control.json` in `--dir`,
/// apply any new commands to an empty world, and write `nova-telemetry.json` each tick.
/// An agent can drive it from another process exactly as it drives `tpt-nova-app`.
/// A rejected control file is reported and the loop keeps running.
fn agent_loop(args: &[String]) -> ExitCode {
    let mut dir = PathBuf::from(".");
    let mut ticks: u64 = 600;
    let mut interval_ms: u64 = 16;
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        let value = it.next();
        match (arg.as_str(), value) {
            ("--dir", Some(v)) => dir = PathBuf::from(v),
            ("--ticks", Some(v)) => match v.parse() {
                Ok(n) => ticks = n,
                Err(_) => return usage_error("--ticks expects a whole number"),
            },
            ("--interval-ms", Some(v)) => match v.parse() {
                Ok(n) => interval_ms = n,
                Err(_) => return usage_error("--interval-ms expects a whole number"),
            },
            (other, _) => return usage_error(&format!("unknown or incomplete option `{other}`")),
        }
    }

    if let Err(e) = std::fs::create_dir_all(&dir) {
        eprintln!("error: cannot create {}: {e}", dir.display());
        return ExitCode::FAILURE;
    }
    let mut world = World::new();
    let mut channel = ControlChannel::new(dir.join("nova-control.json"));
    let mut emitter = TelemetryEmitter::new(FileSink::new(dir.join("nova-telemetry.json")), 1);

    println!(
        "agent loop: {ticks} tick(s) every {interval_ms} ms in {}",
        dir.display()
    );
    for tick in 0..ticks {
        match channel.poll(&mut world) {
            Ok(0) => {}
            Ok(n) => println!("tick {tick}: applied {n} command(s)"),
            Err(e) => eprintln!("tick {tick}: control file rejected: {e}"),
        }
        if let Err(e) = emitter.maybe_emit(&world, tick, 0) {
            eprintln!("error: telemetry write failed: {e}");
            return ExitCode::FAILURE;
        }
        std::thread::sleep(Duration::from_millis(interval_ms));
    }
    println!(
        "done: {} command(s) applied, {} entit(y/ies) alive",
        channel.applied_count(),
        world.entity_count()
    );
    ExitCode::SUCCESS
}

fn usage_error(message: &str) -> ExitCode {
    eprintln!("error: {message}");
    eprintln!("usage: cargo run -p tpt-nova-xtask -- agent-loop [--dir <path>] [--ticks <n>] [--interval-ms <ms>]");
    ExitCode::FAILURE
}

/// `import <file> [--out <path>]`: ingest a mesh file into a scene file.
fn import(args: &[String]) -> ExitCode {
    let mut source: Option<PathBuf> = None;
    let mut out: Option<PathBuf> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--out" => {
                i += 1;
                match args.get(i) {
                    Some(v) => out = Some(PathBuf::from(v)),
                    None => return import_usage("--out needs a value"),
                }
            }
            other if source.is_none() && !other.starts_with("--") => {
                source = Some(PathBuf::from(other));
            }
            other => return import_usage(&format!("unexpected argument `{other}`")),
        }
        i += 1;
    }
    let Some(source) = source else {
        return import_usage("missing <file>");
    };
    let out = out.unwrap_or_else(|| source.with_extension("scene.ron"));
    match run_import(&source, &out) {
        Ok(summary) => {
            println!("{summary}");
            ExitCode::SUCCESS
        }
        Err(message) => {
            eprintln!("error: {message}");
            ExitCode::FAILURE
        }
    }
}

fn run_import(source: &std::path::Path, out: &std::path::Path) -> Result<String, String> {
    let bytes =
        std::fs::read(source).map_err(|e| format!("cannot read {}: {e}", source.display()))?;
    let hash = tpt_nova_scene::content_hash(&bytes);
    let ingested = tpt_nova_ingest::ingest(source)
        .map_err(|e| format!("ingest failed for {}: {e}", source.display()))?;

    let out_dir = out
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(std::path::Path::new("."));
    std::fs::create_dir_all(out_dir)
        .map_err(|e| format!("cannot create {}: {e}", out_dir.display()))?;
    let abs_source = std::fs::canonicalize(source)
        .map_err(|e| format!("cannot resolve {}: {e}", source.display()))?;
    let abs_dir = std::fs::canonicalize(out_dir)
        .map_err(|e| format!("cannot resolve {}: {e}", out_dir.display()))?;
    let relative = abs_source.strip_prefix(&abs_dir).map_err(|_| {
        format!(
            "{} is not inside {}; write the scene next to the asset or in a parent folder",
            source.display(),
            abs_dir.display()
        )
    })?;
    let relative_path = relative.to_string_lossy().replace('\\', "/");

    let mut world = World::new();
    let entity = world.spawn();
    world.add_component(entity, Transform::default());
    world.add_component(
        entity,
        MeshAsset {
            path: relative_path.clone(),
            content_hash: hash,
        },
    );
    if !ingested.convex_parts.is_empty() {
        world.add_component(
            entity,
            Collider3D {
                parts: ingested.convex_parts.clone(),
                ..Default::default()
            },
        );
        world.add_component(
            entity,
            RigidBody3D {
                kind: BodyKind3D::Fixed,
                ..Default::default()
            },
        );
    }
    let bones = ingested.skeleton.bones.len();
    world.add_component(entity, ingested.skeleton);

    tpt_nova_scene::save_to_file(&world, out)
        .map_err(|e| format!("cannot write {}: {e}", out.display()))?;
    Ok(format!(
        "imported {relative_path}: {} mesh(es), {} convex part(s), {bones} bone(s) -> {}",
        ingested.meshes.len(),
        ingested.convex_parts.len(),
        out.display()
    ))
}

fn import_usage(message: &str) -> ExitCode {
    eprintln!("error: {message}");
    eprintln!("usage: cargo run -p tpt-nova-xtask -- import <file> [--out <scene.ron|scene.json>]");
    ExitCode::FAILURE
}

#[cfg(test)]
mod import_tests {
    use super::*;

    #[test]
    fn import_writes_a_scene_whose_asset_still_verifies() {
        let dir = std::env::temp_dir().join(format!("nova_xtask_import_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let workspace = workspace_root();
        let source = dir.join("cube.glb");
        std::fs::copy(workspace.join("assets").join("cube.glb"), &source).unwrap();
        let out = dir.join("cube.scene.ron");

        let summary = run_import(&source, &out).expect("import succeeds");
        assert!(summary.contains("cube.glb"));

        let text = std::fs::read_to_string(&out).unwrap();
        let scene = tpt_nova_scene::from_str(&text, tpt_nova_scene::SceneFormat::Ron).unwrap();
        let asset = scene.entities[0]
            .mesh_asset
            .clone()
            .expect("mesh reference");
        assert_eq!(asset.path, "cube.glb");
        assert!(tpt_nova_scene::verify_mesh_asset(&asset, &dir).is_ok());
        assert!(scene.entities[0].collider_3d.is_some());
        assert_eq!(scene.entities[0].skeleton.as_ref().unwrap().bones.len(), 4);

        // The asset changing after import is detected.
        std::fs::write(dir.join("cube.glb"), b"changed").unwrap();
        assert!(tpt_nova_scene::verify_mesh_asset(&asset, &dir).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
