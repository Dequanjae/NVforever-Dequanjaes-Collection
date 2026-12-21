#[test]
fn host_selects_actual_delirium_agent_not_original_prototype() {
    let host = include_str!("../src/host.rs");
    assert!(host.contains("use crate::agent_controller::{Controller,"));
    assert!(!host.contains("use crate::original_adapter::"));
    let agent = include_str!("../src/agent_controller.rs");
    assert!(agent.contains("Agent::new("));
    assert!(agent.contains(".step_follow("));
    assert!(agent.contains(".set_active_pose("));
    let manifest = include_str!("../Cargo.toml");
    let normal = manifest.split("[dependencies]").nth(1).unwrap().split("[dev-dependencies]").next().unwrap();
    assert!(normal.contains("delirium = { path ="));
    assert!(normal.contains("delirium-data = { path ="));
}
