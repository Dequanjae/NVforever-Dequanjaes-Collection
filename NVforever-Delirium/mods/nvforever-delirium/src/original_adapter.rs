//! Host-used original controller bridge; legacy structs are output data only.
use crate::{controller::{BodyForce, JointTorque}, controller::BodyInput, original_controller as original};
pub use crate::controller::{FrameOutput, Phase};
pub use original::{ContactInput, FrameInput, HitInput};

pub struct Controller {
    core: original::Controller,
    up_in_root: [f32; 3],
    settled: f32,
    recovery: Option<f32>,
    recovery_duration: f32,
    recovery_wait: f32,
}
impl Controller {
    pub fn new(bodies: &[BodyInput]) -> Result<Self, String> {
        let core = original::Controller::new(bodies)?;
        let q = bodies[0].rot;
        Ok(Self { core, up_in_root: crate::recovery::rotate([-q[0], -q[1], -q[2], q[3]], [0., 0., 1.]),
            settled: 0., recovery: None, recovery_duration: 2., recovery_wait: 0. })
    }
    /// Host calls this only for confirmed healthy, fully kinematic native frames.
    pub fn set_animation_reference(&mut self, bodies: &[BodyInput]) -> Result<(), String> {
        self.core.set_animation_reference(bodies)
    }
    pub fn set_recovery_duration(&mut self, duration: f32) -> Result<(), String> {
        if !duration.is_finite() || duration <= 0. || duration > 60. {
            return Err("invalid native get-up duration".into());
        }
        self.recovery_duration = duration;
        Ok(())
    }
    pub fn step(&mut self, frame: FrameInput<'_>) -> Result<FrameOutput, String> {
        let dt = frame.dt;
        let grounded = frame.grounded;
        let hit = frame.hit.is_some();
        let bodies = frame.bodies;
        let contacts = frame.contacts;
        let raw = self.core.step(frame)?;
        let supported = grounded || contacts.iter().any(|c| c.normal[2] > 0.5 && c.impulse > 0.);
        let root = &bodies[0];
        let upright = crate::recovery::rotate(root.rot, self.up_in_root)[2] > 0.7;
        let quiet = root.lin_vel.iter().all(|v| v.abs() < 0.3)
            && root.ang_vel.iter().all(|v| v.abs() < 1.)
            && bodies.iter().all(|b| b.ang_vel.iter().all(|v| v.abs() < 30.));
        let mut out = FrameOutput {
            phase: match raw.phase {
                original::Phase::Balancing => Phase::Balancing,
                original::Phase::Reacting => Phase::Reacting,
                original::Phase::Falling => Phase::Falling,
                original::Phase::Dead => Phase::Dead,
                original::Phase::Suspended => Phase::Suspended,
            },
            joints: raw.joints.into_iter().map(|j| JointTorque { body: j.body, torque: j.torque }).collect(),
            forces: raw.forces.into_iter().map(|f| BodyForce { body: f.body, force: f.force, torque: f.torque }).collect(),
            root_dynamic: raw.phase == original::Phase::Falling || raw.phase == original::Phase::Dead,
            recovery: 0., active: matches!(raw.phase, original::Phase::Reacting | original::Phase::Falling),
        };
        if matches!(out.phase, Phase::Dead | Phase::Suspended) {
            self.settled = 0.;
            self.recovery = None;
            self.recovery_wait = 0.;
            return Ok(out);
        }
        if hit {
            self.recovery = None;
            self.settled = 0.;
            self.recovery_wait = 0.;
        }
        if let Some(progress) = self.recovery.as_mut() {
            // shortcut: installed native clips, not physical get-up; replace when a physical recovery exists.
            *progress = (*progress + dt / self.recovery_duration).min(1.);
            out.phase = Phase::Recovering;
            out.active = false;
            out.root_dynamic = false;
            out.recovery = *progress;
            for j in &mut out.joints { j.torque = [0.; 3]; }
            for f in &mut out.forces { f.force = [0.; 3]; f.torque = [0.; 3]; }
            if *progress >= 1. {
                if grounded && upright && quiet {
                    self.recovery = None;
                    self.settled = 0.;
                    out.phase = Phase::Balancing;
                } else {
                    self.recovery_wait += dt;
                    if self.recovery_wait > 1. { return Err("native get-up failed stable upright feedback; release to native fallback".into()); }
                }
            }
        } else if out.phase == Phase::Falling && supported && quiet {
            self.settled += dt;
            if self.settled >= 0.5 {
                self.recovery = Some(0.);
                self.recovery_wait = 0.;
                out.phase = Phase::Recovering;
                out.active = false;
                out.root_dynamic = false;
                for j in &mut out.joints { j.torque = [0.; 3]; }
                for f in &mut out.forces { f.force = [0.; 3]; f.torque = [0.; 3]; }
            }
        } else { self.settled = 0.; }
        Ok(out)
    }
}
