//! Host/controller exchange types. Positions and velocities use SI units.
//! Shared contracts are independent of the archived Delirium implementation.
#[derive(Clone, Debug)]
pub struct BodyInput {
    pub name: String,
    pub parent: i32,
    pub mass: f32,
    pub pos: [f32; 3],
    pub rot: [f32; 4],
    pub lin_vel: [f32; 3],
    pub ang_vel: [f32; 3],
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Phase {
    Balancing,
    Reacting,
    Falling,
    Settled,
    Recovering,
    Dead,
    Suspended,
}
#[derive(Clone, Debug)]
pub struct BodyForce {
    pub body: u16,
    pub force: [f32; 3],
    pub torque: [f32; 3],
}
#[derive(Clone, Debug)]
pub struct JointTorque {
    pub body: u16,
    pub torque: [f32; 3],
}
pub struct FrameOutput {
    pub phase: Phase,
    pub joints: Vec<JointTorque>,
    pub forces: Vec<BodyForce>,
    pub root_dynamic: bool,
    pub recovery: f32,
    pub active: bool,
}

#[derive(Clone, Debug)]
pub struct MotorOutput {
    pub body: u16,
    pub rot: [f32; 4],
    pub stiffness: f32,
    pub damping: f32,
    pub max_torque: f32,
}
