//! External control file: parse and hot-apply `nova-control.json`.
//!
//! Two formats are accepted:
//!
//! - The **formal protocol** (`{"protocol": 1, "commands": [...]}`), defined by
//!   `tpt-nova-agent-api` and documented in `docs/AGENT_PROTOCOL.md`. This is
//!   the supported format.
//! - The **legacy editor format** (`{"set_rotation": {"x","y","z"}}`), which
//!   rotates the cube only. It is deprecated: it still applies for one release
//!   and logs a warning on every use. Migrate to the formal format.

use super::*;
use tpt_nova_agent_api::{apply_commands, ControlFile as ProtocolFile, PROTOCOL_VERSION};

/// Largest control file read. Matches the agent API's cap so a hostile or
/// corrupt file cannot exhaust memory on every poll.
const MAX_CONTROL_BYTES: u64 = 1 << 20;

/// Largest number of commands applied from one file (same cap as the agent API).
const MAX_COMMANDS: usize = 10_000;

/// Legacy editor-only control file. Deprecated; see the module docs.
#[derive(Debug, Deserialize, Default)]
struct LegacyControlFile {
    #[serde(default)]
    set_rotation: Option<RotationXYZ>,
}

#[derive(Debug, Deserialize, Default)]
struct RotationXYZ {
    x: f32,
    y: f32,
    z: f32,
}

pub(crate) fn apply_control(
    world: &mut World,
    cube: Entity,
    last_mtime: &mut Option<u64>,
    path: &str,
) {
    let meta = match std::fs::metadata(path) {
        Ok(m) => m,
        Err(_) => return,
    };
    let mtime = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d: Duration| d.as_millis() as u64);
    if mtime == *last_mtime {
        return;
    }
    *last_mtime = mtime;

    if meta.len() > MAX_CONTROL_BYTES {
        log::warn!("control file exceeds {MAX_CONTROL_BYTES} bytes; ignored");
        return;
    }
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(_) => return,
    };
    apply_text(world, cube, &text);
}

/// Apply one control-file body. Pure over `text`, so it is testable without
/// touching the filesystem.
pub(crate) fn apply_text(world: &mut World, cube: Entity, text: &str) {
    let value: serde_json::Value = match serde_json::from_str(text) {
        Ok(v) => v,
        Err(e) => {
            log::warn!("bad control file: {e}");
            return;
        }
    };
    if value.get("protocol").is_some() {
        apply_formal(world, text);
    } else {
        apply_legacy(world, cube, text);
    }
}

fn apply_formal(world: &mut World, text: &str) {
    let file = match ProtocolFile::from_json(text) {
        Ok(f) => f,
        Err(e) => {
            log::warn!("bad control file: {e}");
            return;
        }
    };
    if file.protocol != PROTOCOL_VERSION {
        log::warn!(
            "control file protocol {} is not supported (expected {PROTOCOL_VERSION}); ignored",
            file.protocol
        );
        return;
    }
    if file.commands.len() > MAX_COMMANDS {
        log::warn!(
            "control file has {} commands (max {MAX_COMMANDS}); ignored",
            file.commands.len()
        );
        return;
    }
    match apply_commands(world, &file.commands) {
        Ok(()) => log::info!("applied {} control command(s)", file.commands.len()),
        Err(e) => log::warn!("control file rejected: {e}"),
    }
}

fn apply_legacy(world: &mut World, cube: Entity, text: &str) {
    let ctrl: LegacyControlFile = match serde_json::from_str(text) {
        Ok(c) => c,
        Err(e) => {
            log::warn!("bad control file: {e}");
            return;
        }
    };
    if let Some(rot) = ctrl.set_rotation {
        log::warn!(
            "control file uses the deprecated set_rotation format; migrate to \
             {{\"protocol\": {PROTOCOL_VERSION}, \"commands\": [...]}} (see docs/AGENT_PROTOCOL.md)"
        );
        if let Some(t) = world.get_component_mut::<Transform>(cube) {
            t.rotation = Quat::from_euler(EulerRot::XYZ, rot.x, rot.y, rot.z);
            log::info!("hot-applied rotation x={} y={} z={}", rot.x, rot.y, rot.z);
        }
    }
}

#[cfg(test)]
mod control_format_tests {
    use super::*;

    fn cube_world() -> (World, Entity) {
        let mut world = World::new();
        let cube = world.spawn();
        world.add_component(cube, Transform::default());
        (world, cube)
    }

    #[test]
    fn formal_protocol_rotates_the_named_entity() {
        let (mut world, cube) = cube_world();
        let text = format!(
            r#"{{"protocol":1,"commands":[{{"op":"set_rotation","target":{{"Id":"{cube}"}},"rotation_euler_xyz":[0.1,0.2,0.3]}}]}}"#
        );
        apply_text(&mut world, cube, &text);
        let rot = world.get_component::<Transform>(cube).unwrap().rotation;
        assert!(rot.abs_diff_eq(Quat::from_euler(EulerRot::XYZ, 0.1, 0.2, 0.3), 1e-6));
    }

    #[test]
    fn unsupported_protocol_is_ignored() {
        let (mut world, cube) = cube_world();
        let text = r#"{"protocol":99,"commands":[{"op":"set_rotation","target":{"Id":"e0#0"},"rotation_euler_xyz":[0.1,0.2,0.3]}]}"#;
        apply_text(&mut world, cube, text);
        assert_eq!(
            world.get_component::<Transform>(cube).unwrap().rotation,
            Quat::IDENTITY
        );
    }

    #[test]
    fn legacy_set_rotation_still_applies() {
        let (mut world, cube) = cube_world();
        apply_text(
            &mut world,
            cube,
            r#"{"set_rotation":{"x":0.3,"y":0.6,"z":0.9}}"#,
        );
        let rot = world.get_component::<Transform>(cube).unwrap().rotation;
        assert!(rot.abs_diff_eq(Quat::from_euler(EulerRot::XYZ, 0.3, 0.6, 0.9), 1e-6));
    }

    #[test]
    fn malformed_json_changes_nothing() {
        let (mut world, cube) = cube_world();
        apply_text(&mut world, cube, "{not json");
        assert_eq!(
            world.get_component::<Transform>(cube).unwrap().rotation,
            Quat::IDENTITY
        );
    }
}
