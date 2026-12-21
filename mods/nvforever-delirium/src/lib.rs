//! Single-actor NVForever / Delirium feasibility prototype.
pub mod controller;
pub mod agent_controller;
pub mod ground_reference;
pub mod discovery;
pub mod stock_feedback;
pub mod original_controller;
pub mod original_adapter;
pub mod actuation;
pub mod dynamics;
pub mod recovery;

// Host imports must never execute in native unit tests.
#[cfg(target_arch = "wasm32")]
mod host;
