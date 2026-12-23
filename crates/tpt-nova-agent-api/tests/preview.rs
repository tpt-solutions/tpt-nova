//! Dry-run preview: it must agree with `apply_command` and never mutate the world.

use tpt_nova_agent_api::preview::preview_commands;
use tpt_nova_agent_api::{apply_command, apply_commands, AgentCommand, EntityRef};
use tpt_nova_ecs::World;

fn spawn(name: &str, translation: [f32; 3], mesh: Option<&str>) -> AgentCommand {
    AgentCommand::Spawn {
        name: Some(name.into()),
        translation,
        mesh: mesh.map(String::from),
    }
}

fn set_translation(name: &str, translation: [f32; 3]) -> AgentCommand {
    AgentCommand::SetTransform {
        target: EntityRef::Name(name.into()),
        translation: Some(translation),
        rotation_euler_xyz: None,
        scale: None,
    }
}

fn world_with_player() -> World {
    let mut world = World::new();
    apply_commands(&mut world, &[spawn("player", [0.0; 3], Some("cube"))]).unwrap();
    world
}

#[test]
fn preview_flags_valid_and_invalid_commands_without_mutating() {
    let world = world_with_player();
    let batch = vec![
        set_translation("player", [1.0, 0.0, 0.0]),
        AgentCommand::Despawn {
            target: EntityRef::Name("ghost".into()),
        },
        spawn("ball", [0.0; 3], Some("sphere")),
        spawn("crate", [2.0, 0.0, 0.0], Some("cube")),
    ];

    let preview = preview_commands(&world, &batch);

    let oks: Vec<bool> = preview.iter().map(|p| p.ok).collect();
    assert_eq!(oks, vec![true, false, false, true]);
    assert!(preview[1].error.as_deref().unwrap().contains("ghost"));
    assert!(preview[2].error.as_deref().unwrap().contains("sphere"));
    assert_eq!(
        preview[3].summary,
        "spawn cube at [2.0, 0.0, 0.0] named 'crate'"
    );
    // Preview is read-only: only the original entity exists.
    assert_eq!(world.entity_count(), 1);
}

#[test]
fn preview_agrees_with_apply_for_each_command() {
    let batch = [
        set_translation("player", [1.0, 2.0, 3.0]),
        AgentCommand::SetRotation {
            target: EntityRef::Name("player".into()),
            rotation_euler_xyz: [0.0, 0.0, 0.0],
        },
        AgentCommand::Despawn {
            target: EntityRef::Name("ghost".into()),
        },
        spawn("ball", [0.0; 3], Some("sphere")),
        spawn("crate", [2.0, 0.0, 0.0], None),
    ];

    for (i, cmd) in batch.iter().enumerate() {
        let predicted = preview_commands(&world_with_player(), std::slice::from_ref(cmd))[0].ok;
        let mut fresh = world_with_player();
        let applied = apply_command(&mut fresh, cmd).is_ok();
        assert_eq!(
            predicted, applied,
            "preview and apply disagree on command {i}"
        );
    }
}
