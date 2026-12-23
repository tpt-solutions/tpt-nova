//! Dry-run preview of an agent command batch.
//!
//! [`preview_commands`] checks each command with the same rules
//! [`apply_command`](crate::apply_command) uses, and describes what the command would
//! do. It never mutates the world, so an agent can validate a batch before applying it.
//!
//! Scope: it returns a per-command summary, not a full world diff. A complete
//! simulated result would need a clone or snapshot of the world, and `World` has
//! neither, so the preview answers "would this command be accepted, and what is it
//! for" rather than "what would the world look like afterwards".

use serde::Serialize;
use tpt_nova_ecs::{Entity, World};
use tpt_nova_splat::{Aabb, SplatCloud};

use crate::{resolve, AgentApiError, AgentCommand, EntityRef};

/// The result of previewing one command in a batch.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CommandPreview {
    /// Position of the command in the batch.
    pub index: usize,
    /// Whether `apply_command` would accept this command against the current world.
    pub ok: bool,
    /// What the command would do. Always filled, so a rejected command still says
    /// which operation it was.
    pub summary: String,
    /// Why the command would be rejected, when `ok` is false.
    pub error: Option<String>,
}

/// Preview a batch against `world` without changing it.
///
/// Each command is checked against the world as it is now. Commands are not chained,
/// so a `Spawn` earlier in the batch does not make a later `SetTransform` on its name
/// valid here. Use it as a first check, not a guarantee for a batch that depends on
/// its own earlier commands.
pub fn preview_commands(world: &World, commands: &[AgentCommand]) -> Vec<CommandPreview> {
    commands
        .iter()
        .enumerate()
        .map(|(index, cmd)| match check(world, cmd) {
            Ok(summary) => CommandPreview {
                index,
                ok: true,
                summary,
                error: None,
            },
            Err(err) => CommandPreview {
                index,
                ok: false,
                summary: op_name(cmd).to_string(),
                error: Some(err.to_string()),
            },
        })
        .collect()
}

fn check(world: &World, cmd: &AgentCommand) -> Result<String, AgentApiError> {
    match cmd {
        AgentCommand::Spawn {
            name,
            translation,
            mesh,
        } => {
            match mesh.as_deref() {
                None | Some("cube") => {}
                Some(other) => return Err(AgentApiError::UnsupportedMesh(other.to_string())),
            }
            let kind = mesh.as_deref().unwrap_or("empty");
            let named = name
                .as_deref()
                .map(|n| format!(" named '{n}'"))
                .unwrap_or_default();
            Ok(format!("spawn {kind} at {translation:?}{named}"))
        }
        AgentCommand::Despawn { target } => {
            let e = resolve(world, target)?;
            Ok(format!("despawn {}", label(target, e)))
        }
        AgentCommand::SetTransform { target, .. } => {
            let e = resolve(world, target)?;
            Ok(format!("set transform of {}", label(target, e)))
        }
        AgentCommand::SetRotation { target, .. } => {
            let e = resolve(world, target)?;
            Ok(format!("set rotation of {}", label(target, e)))
        }
        AgentCommand::CropSplat { target, min, max } => {
            let e = splat_target(world, target)?;
            let mut cloud = world
                .get_component::<SplatCloud>(e)
                .cloned()
                .ok_or_else(|| AgentApiError::UnknownEntity(format!("{e}")))?;
            // Crop a copy with the same routine apply_command uses, so an empty result
            // is reported here exactly as it would be on apply.
            cloud.crop(&Aabb {
                min: *min,
                max: *max,
            });
            if cloud.is_empty() {
                return Err(AgentApiError::Splat("crop removed every splat".to_string()));
            }
            Ok(format!(
                "crop {} from {} to {} splats",
                label(target, e),
                world
                    .get_component::<SplatCloud>(e)
                    .map(|c| c.len())
                    .unwrap_or(0),
                cloud.len()
            ))
        }
        AgentCommand::RegenerateSplatProxy { target, .. } => {
            let e = splat_target(world, target)?;
            // Proxy generation can still fail on its own (for example an empty
            // result); that is only found when the command runs.
            Ok(format!(
                "regenerate collision proxy of {}",
                label(target, e)
            ))
        }
    }
}

/// Resolve a target and require it to carry a `SplatCloud`, as `apply_command` does.
fn splat_target(world: &World, target: &EntityRef) -> Result<Entity, AgentApiError> {
    let e = resolve(world, target)?;
    if world.get_component::<SplatCloud>(e).is_none() {
        return Err(AgentApiError::UnknownEntity(format!("{e}")));
    }
    Ok(e)
}

fn label(target: &EntityRef, e: Entity) -> String {
    match target {
        EntityRef::Id(_) => format!("{e}"),
        EntityRef::Name(n) => format!("'{n}' ({e})"),
    }
}

fn op_name(cmd: &AgentCommand) -> &'static str {
    match cmd {
        AgentCommand::Spawn { .. } => "spawn",
        AgentCommand::Despawn { .. } => "despawn",
        AgentCommand::SetTransform { .. } => "set_transform",
        AgentCommand::SetRotation { .. } => "set_rotation",
        AgentCommand::CropSplat { .. } => "crop_splat",
        AgentCommand::RegenerateSplatProxy { .. } => "regenerate_splat_proxy",
    }
}
