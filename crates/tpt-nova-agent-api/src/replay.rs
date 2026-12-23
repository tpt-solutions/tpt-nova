//! Record and replay agent sessions as deterministic regression tests.
//!
//! A [`ReplayRecorder`] applies command batches to a world and keeps, for each tick,
//! the batch and the telemetry frame it produced. [`verify`] re-runs a saved log from
//! an empty world and reports the first step whose telemetry no longer matches. A
//! recorded log checked into the repo is a golden file: the same agent session must
//! keep producing the same world state, on every platform the test suite runs on.

use serde::{Deserialize, Serialize};
use tpt_nova_ecs::World;
use tpt_nova_telemetry::{dump_world, TelemetryFrame};

use crate::{apply_commands, AgentApiError, AgentCommand, PROTOCOL_VERSION};

/// One recorded tick: the batch applied and the frame that resulted.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReplayStep {
    pub tick: u64,
    pub commands: Vec<AgentCommand>,
    pub telemetry: TelemetryFrame,
}

/// A complete recorded session.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReplayLog {
    pub protocol_version: u32,
    pub seed: u64,
    pub steps: Vec<ReplayStep>,
}

/// Why a saved log no longer replays identically.
#[derive(Debug, Clone, PartialEq)]
pub enum ReplayMismatch {
    /// The log was written for a different protocol version.
    Protocol { found: u32, supported: u32 },
    /// A recorded batch no longer applies cleanly.
    Apply { step: usize, message: String },
    /// The replayed telemetry differs from the recorded frame.
    Telemetry { step: usize, tick: u64 },
}

/// Builds a [`ReplayLog`] while applying batches to a live world.
pub struct ReplayRecorder {
    seed: u64,
    world: World,
    steps: Vec<ReplayStep>,
}

impl ReplayRecorder {
    /// Start a session from an empty world. `seed` is recorded in the telemetry.
    pub fn new(seed: u64) -> Self {
        ReplayRecorder {
            seed,
            world: World::new(),
            steps: Vec::new(),
        }
    }

    /// The world as it stands after the batches recorded so far.
    pub fn world(&self) -> &World {
        &self.world
    }

    /// Apply `commands` at `tick` and record the batch and the resulting frame.
    /// On error the batch is not recorded.
    pub fn record(&mut self, tick: u64, commands: &[AgentCommand]) -> Result<(), AgentApiError> {
        apply_commands(&mut self.world, commands)?;
        self.steps.push(ReplayStep {
            tick,
            commands: commands.to_vec(),
            telemetry: dump_world(&self.world, tick, self.seed),
        });
        Ok(())
    }

    /// Finish the session and return the log.
    pub fn finish(self) -> ReplayLog {
        ReplayLog {
            protocol_version: PROTOCOL_VERSION,
            seed: self.seed,
            steps: self.steps,
        }
    }
}

/// Re-run `log` from an empty world and check every step's telemetry.
pub fn verify(log: &ReplayLog) -> Result<(), ReplayMismatch> {
    if log.protocol_version != PROTOCOL_VERSION {
        return Err(ReplayMismatch::Protocol {
            found: log.protocol_version,
            supported: PROTOCOL_VERSION,
        });
    }
    let mut world = World::new();
    for (step_index, step) in log.steps.iter().enumerate() {
        apply_commands(&mut world, &step.commands).map_err(|e| ReplayMismatch::Apply {
            step: step_index,
            message: e.to_string(),
        })?;
        if dump_world(&world, step.tick, log.seed) != step.telemetry {
            return Err(ReplayMismatch::Telemetry {
                step: step_index,
                tick: step.tick,
            });
        }
    }
    Ok(())
}
