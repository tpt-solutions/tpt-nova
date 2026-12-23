//! Regenerate the checked-in JSON Schemas in `docs/schema/` from the Rust types.
//!
//! Run after changing a type that an agent reads or writes:
//!
//! ```text
//! cargo run -p tpt-nova-agent-api --example export_schemas
//! ```
//!
//! The `checked_in_schemas_match_the_rust_types` test fails until this is re-run.

use std::path::PathBuf;

use tpt_nova_agent_api::schema::{control_file_schema, telemetry_frame_schema};

fn main() -> std::io::Result<()> {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/schema");
    std::fs::create_dir_all(&dir)?;
    let outputs = [
        ("control-file.schema.json", control_file_schema()),
        ("telemetry-frame.schema.json", telemetry_frame_schema()),
    ];
    for (name, schema) in outputs {
        let text = serde_json::to_string_pretty(&schema).expect("schema serializes");
        let path = dir.join(name);
        std::fs::write(&path, text + "\n")?;
        println!("wrote {}", path.display());
    }
    Ok(())
}
