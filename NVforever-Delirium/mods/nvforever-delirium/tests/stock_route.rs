#[test]
fn stock_host_uses_positional_motors_and_no_custom_dynamics_imports() {
    let host=include_str!("../src/host.rs");
    assert!(host.contains(".motor_targets(inputs)"));
    assert!(host.contains("physical_rig::set_targets"));
    assert!(host.contains("physical_rig::body_states"));
    assert!(!host.contains("physical_rig_dynamics"));
    assert!(!host.contains("actuation::prepare("));
    let wit=include_str!("../vendor/nvforever-codemod/wit-v04/world.wit");
    assert!(!wit.contains("physical-rig-dynamics"));
}
