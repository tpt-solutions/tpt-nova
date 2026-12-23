//! Agent-simulation starter. An external agent proposes command batches. Each batch is
//! dry-run first. A batch with any rejected command is refused whole, so nothing is
//! half-applied. Accepted batches are recorded, and the recorded session can be
//! replayed later as a regression test.

use tpt_nova_agent_api::preview::{preview_commands, CommandPreview};
use tpt_nova_agent_api::replay::{ReplayLog, ReplayRecorder};
use tpt_nova_agent_api::{AgentApiError, AgentCommand, EntityRef};

/// Preview `batch` against the recorder's world. If every command is accepted, apply
/// it at `tick` and record it. Otherwise change nothing. Returns the preview either way,
/// so the agent can see which commands were refused and why.
pub fn propose(
    recorder: &mut ReplayRecorder,
    tick: u64,
    batch: &[AgentCommand],
) -> Result<Vec<CommandPreview>, AgentApiError> {
    let preview = preview_commands(recorder.world(), batch);
    if preview.iter().all(|p| p.ok) {
        recorder.record(tick, batch)?;
    }
    Ok(preview)
}

/// A small recorded session: spawn a player, move it, then spawn a crate and remove it.
pub fn demo_session() -> ReplayLog {
    let mut recorder = ReplayRecorder::new(1);
    let steps: [(u64, Vec<AgentCommand>); 3] = [
        (
            0,
            vec![AgentCommand::Spawn {
                name: Some("player".into()),
                translation: [0.0, 0.0, 0.0],
                mesh: Some("cube".into()),
            }],
        ),
        (
            1,
            vec![AgentCommand::SetTransform {
                target: EntityRef::Name("player".into()),
                translation: Some([3.0, 0.0, 0.0]),
                rotation_euler_xyz: None,
                scale: None,
            }],
        ),
        (
            2,
            vec![
                AgentCommand::Spawn {
                    name: Some("crate".into()),
                    translation: [1.0, 0.0, 0.0],
                    mesh: Some("cube".into()),
                },
                AgentCommand::Despawn {
                    target: EntityRef::Name("crate".into()),
                },
            ],
        ),
    ];
    for (tick, batch) in steps {
        recorder
            .record(tick, &batch)
            .expect("the demo session is valid by construction");
    }
    recorder.finish()
}

#[cfg(test)]
mod tests {
    use super::*;
    use tpt_nova_agent_api::replay::verify;

    fn spawn(name: &str, mesh: &str) -> AgentCommand {
        AgentCommand::Spawn {
            name: Some(name.into()),
            translation: [0.0; 3],
            mesh: Some(mesh.into()),
        }
    }

    #[test]
    fn accepted_batch_is_applied_and_recorded() {
        let mut rec = ReplayRecorder::new(1);
        let preview = propose(&mut rec, 0, &[spawn("a", "cube")]).unwrap();
        assert!(preview.iter().all(|p| p.ok));
        assert_eq!(rec.world().entity_count(), 1);
    }

    #[test]
    fn batch_with_a_bad_command_changes_nothing() {
        let mut rec = ReplayRecorder::new(1);
        let batch = [spawn("ok", "cube"), spawn("ball", "sphere")];
        let preview = propose(&mut rec, 0, &batch).unwrap();
        assert!(preview.iter().any(|p| !p.ok), "the sphere is refused");
        assert_eq!(
            rec.world().entity_count(),
            0,
            "a refused batch leaves no entity behind"
        );
    }

    #[test]
    fn demo_session_replays_identically() {
        let log = demo_session();
        assert_eq!(log.steps.len(), 3);
        verify(&log).expect("recorded session replays");
    }
}
