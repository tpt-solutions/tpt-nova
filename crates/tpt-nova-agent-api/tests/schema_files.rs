//! The checked-in schemas in `docs/schema/` must match the Rust types exactly.

use tpt_nova_agent_api::schema::{control_file_schema, telemetry_frame_schema};

fn checked_in(name: &str) -> serde_json::Value {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/schema/");
    let text = std::fs::read_to_string(format!("{path}{name}"))
        .unwrap_or_else(|e| panic!("cannot read {name}: {e}; run the export_schemas example"));
    serde_json::from_str(&text).expect("checked-in schema is valid JSON")
}

#[test]
fn checked_in_schemas_match_the_rust_types() {
    assert_eq!(
        checked_in("control-file.schema.json"),
        control_file_schema(),
        "control-file schema is stale; run `cargo run -p tpt-nova-agent-api --example export_schemas`"
    );
    assert_eq!(
        checked_in("telemetry-frame.schema.json"),
        telemetry_frame_schema(),
        "telemetry-frame schema is stale; run `cargo run -p tpt-nova-agent-api --example export_schemas`"
    );
}
