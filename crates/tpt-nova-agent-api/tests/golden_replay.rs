//! Golden regression test: a fixed agent session must keep producing the same world.
//!
//! The session avoids trigonometry, whose last-bit results can differ between platform
//! math libraries, so the golden file is the same on Windows, Linux and macOS. The CI
//! test matrix runs this test on all three, which makes it the cross-platform
//! determinism check for the agent loop.
//!
//! To accept an intended change, regenerate the file:
//! `NOVA_UPDATE_GOLDEN=1 cargo test -p tpt-nova-agent-api --test golden_replay`

use std::path::PathBuf;

use tpt_nova_agent_api::replay::{verify, ReplayLog, ReplayRecorder};
use tpt_nova_agent_api::{AgentCommand, EntityRef};

const SEED: u64 = 7;

fn golden_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden/session.replay.json")
}

fn named(name: &str) -> EntityRef {
    EntityRef::Name(name.into())
}

fn session() -> Vec<(u64, Vec<AgentCommand>)> {
    vec![
        (
            0,
            vec![
                AgentCommand::Spawn {
                    name: Some("player".into()),
                    translation: [0.0, 0.0, 0.0],
                    mesh: Some("cube".into()),
                },
                AgentCommand::Spawn {
                    name: Some("crate".into()),
                    translation: [2.0, 0.0, 0.0],
                    mesh: Some("cube".into()),
                },
            ],
        ),
        (
            1,
            vec![AgentCommand::SetTransform {
                target: named("player"),
                translation: Some([1.0, 2.0, 3.0]),
                rotation_euler_xyz: None,
                scale: Some([2.0, 2.0, 2.0]),
            }],
        ),
        (
            2,
            vec![AgentCommand::SetRotation {
                target: named("crate"),
                rotation_euler_xyz: [0.0, 0.0, 0.0],
            }],
        ),
        (
            3,
            vec![AgentCommand::Despawn {
                target: named("crate"),
            }],
        ),
    ]
}

fn record_session() -> ReplayLog {
    let mut recorder = ReplayRecorder::new(SEED);
    for (tick, commands) in session() {
        recorder
            .record(tick, &commands)
            .expect("golden session applies cleanly");
    }
    recorder.finish()
}

fn read_golden() -> ReplayLog {
    let text = std::fs::read_to_string(golden_path())
        .expect("golden file missing; regenerate with NOVA_UPDATE_GOLDEN=1");
    serde_json::from_str(&text).expect("golden file is a valid replay log")
}

#[test]
fn golden_session_matches_engine_and_replays_identically() {
    let fresh = record_session();
    if std::env::var_os("NOVA_UPDATE_GOLDEN").is_some() {
        std::fs::create_dir_all(golden_path().parent().unwrap()).unwrap();
        let text = serde_json::to_string_pretty(&fresh).unwrap();
        std::fs::write(golden_path(), text + "\n").unwrap();
    }
    let golden = read_golden();
    assert_eq!(
        fresh,
        golden,
        "engine output drifted from the golden session; if intended, regenerate with NOVA_UPDATE_GOLDEN=1"
    );
    verify(&golden).expect("the golden session must replay identically");
}
