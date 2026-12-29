// SPDX-License-Identifier: GPL-3.0-only
//! Original muscle-response core. SI units, Z-up, world xyzw quaternions.
//! The host owns integration and the bullet impulse; errors require drive cleanup.
//! No GTA IV assets, tuning, Delirium runtime or process-global character slots.
use crate::controller::BodyInput;
#[path = "support_step.rs"]
mod support_step;

#[derive(Clone, Copy)]
pub struct ContactInput {
    pub body: u16,
    pub point: [f32; 3],
    pub normal: [f32; 3],
    pub impulse: f32,
}
#[derive(Clone, Copy)]
pub struct HitInput {
    pub point: [f32; 3],
    pub direction: [f32; 3],
    pub delta_velocity: f32,
    pub body_part: u8,
}
pub struct FrameInput<'a> {
    pub bodies: &'a [BodyInput],
    pub contacts: &'a [ContactInput],
    pub hit: Option<HitInput>,
    pub dt: f32,
    pub dead: bool,
    pub suspended: bool,
    pub grounded: bool,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Phase {
    Balancing,
    Reacting,
    Falling,
    Dead,
    Suspended,
}
pub struct BodyForce {
    pub body: u16,
    pub force: [f32; 3],
    pub torque: [f32; 3],
}
pub struct JointTorque {
    pub body: u16,
    pub torque: [f32; 3],
}
pub struct FrameOutput {
    pub phase: Phase,
    pub joints: Vec<JointTorque>,
    pub forces: Vec<BodyForce>,
}

pub struct Controller {
    stepper: support_step::Planner,
    reference: Vec<BodyInput>,
    local: Vec<[f32; 4]>,
    up_in_root: [f32; 3],
    right_in_root: [f32; 3],
    wound: Option<HitInput>,
    remaining: f32,
    dead: bool,
    failed: bool,
}
impl Controller {
    pub fn new(bodies: &[BodyInput]) -> Result<Self, String> {
        validate(bodies)?;
        let find = |side: &str| {
            bodies.iter().find(|b| {
                let n = b.name.to_ascii_lowercase();
                n.contains(side) && n.contains("foot")
            })
        };
        let right = match (find("l "), find("r ")) {
            (Some(l), Some(r)) => unit(sub(r.pos, l.pos)),
            _ => [1., 0., 0.],
        };
        let root_inverse = inverse(bodies[0].rot);
        Ok(Self {
            stepper: support_step::Planner::new(bodies),
            reference: bodies.to_vec(),
            local: locals(bodies),
            up_in_root: rotate(root_inverse, [0., 0., 1.]),
            right_in_root: rotate(root_inverse, right),
            wound: None,
            remaining: 0.,
            dead: false,
            failed: false,
        })
    }
    /// Supply actual native animation targets, never previous modified output.
    pub fn set_animation_reference(&mut self, bodies: &[BodyInput]) -> Result<(), String> {
        self.check_layout(bodies)?;
        self.local = locals(bodies);
        self.reference.clone_from_slice(bodies);
        Ok(())
    }
    fn check_layout(&self, bodies: &[BodyInput]) -> Result<(), String> {
        validate(bodies)?;
        if bodies.len() != self.reference.len()
            || bodies
                .iter()
                .zip(&self.reference)
                .any(|(a, b)| a.name != b.name || a.parent != b.parent || a.mass != b.mass)
        {
            return Err("body layout changed; recreate original controller".into());
        }
        Ok(())
    }
    pub fn step(&mut self, frame: FrameInput<'_>) -> Result<FrameOutput, String> {
        if self.failed {
            return Err("controller failed; clear drives and recreate".into());
        }
        let output = self.step_inner(frame);
        if output.is_err() {
            self.failed = true;
            self.wound = None;
            self.remaining = 0.;
        }
        output
    }
    fn step_inner(&mut self, f: FrameInput<'_>) -> Result<FrameOutput, String> {
        self.check_layout(f.bodies)?;
        if !f.dt.is_finite() || f.dt <= 0. || f.dt > 0.05 {
            return Err("invalid original controller timestep".into());
        }
        if f.contacts.len() > 64 {
            return Err("too many contact records".into());
        }
        for c in f.contacts {
            if usize::from(c.body) >= f.bodies.len()
                || !finite(c.point)
                || !finite(c.normal)
                || length(c.normal) < 0.5
                || length(c.normal) > 1.5
                || !c.impulse.is_finite()
                || c.impulse < 0.
            {
                return Err("invalid contact feedback".into());
            }
        }
        if let Some(h) = f.hit {
            if usize::from(h.body_part) >= f.bodies.len()
                || !finite(h.point)
                || !finite(h.direction)
                || h.direction.iter().any(|x| x.abs() > 1.01)
                || !h.delta_velocity.is_finite()
                || h.delta_velocity < 0.
                || h.delta_velocity > 100.
            {
                return Err("invalid hit feedback".into());
            }
        }
        self.dead |= f.dead;
        let zero = |phase| FrameOutput {
            phase,
            joints: (1..f.bodies.len())
                .map(|i| JointTorque {
                    body: i as u16,
                    torque: [0.; 3],
                })
                .collect(),
            forces: (0..f.bodies.len())
                .map(|i| BodyForce {
                    body: i as u16,
                    force: [0.; 3],
                    torque: [0.; 3],
                })
                .collect(),
        };
        if self.dead {
            self.stepper.reset();
            self.wound = None;
            self.remaining = 0.;
            return Ok(zero(Phase::Dead));
        }
        if f.suspended {
            self.stepper.reset();
            self.wound = None;
            self.remaining = 0.;
            return Ok(zero(Phase::Suspended));
        }
        if let Some(hit) = f.hit {
            self.wound = Some(hit);
            self.remaining = 2.2;
        } else {
            self.remaining = (self.remaining - f.dt).max(0.);
        }
        let upright = rotate(f.bodies[0].rot, self.up_in_root)[2];
        let falling = upright < 0.5 || (!f.grounded && f.bodies[0].lin_vel[2] < -0.8);
        let phase = if falling {
            Phase::Falling
        } else if self.remaining > 0. {
            Phase::Reacting
        } else {
            Phase::Balancing
        };
        if phase == Phase::Balancing {
            self.stepper.reset();
            self.wound = None;
            return Ok(zero(phase));
        }
        let mut out = zero(phase);
        if let Some(drive) = self.stepper.drive(
            f.bodies,
            f.contacts,
            f.dt,
            phase == Phase::Reacting && f.grounded,
        ) {
            let i = usize::from(drive.body);
            out.forces[i] = drive;
        }
        let right = rotate(f.bodies[0].rot, self.right_in_root);
        for j in &mut out.joints {
            let i = usize::from(j.body);
            let b = &f.bodies[i];
            let parent = &f.bodies[b.parent as usize];
            let mut target = self.local[i];
            if let Some(hit) = self.wound {
                let name = b.name.to_ascii_lowercase();
                if name.contains("spine") || i == usize::from(hit.body_part) {
                    // Authored pose response only: the host already applied the impact.
                    let strength = (hit.delta_velocity / 2.).clamp(0., 1.);
                    let shock = ((self.remaining - 1.45) / 0.75).clamp(0., 1.);
                    let pain = (self.remaining / 2.2).clamp(0., 1.);
                    let lean_axis = unit(cross(
                        [0., 0., 1.],
                        [hit.direction[0], hit.direction[1], 0.],
                    ));
                    let lean = multiply(
                        axis_angle(lean_axis, 0.3 * strength * shock),
                        axis_angle(right, -0.16 * strength * pain),
                    );
                    target = multiply(
                        multiply(multiply(inverse(parent.rot), lean), parent.rot),
                        target,
                    );
                }
            }
            let actual = multiply(inverse(parent.rot), b.rot);
            let mut error = multiply(target, inverse(actual));
            if error[3] < 0. {
                error = error.map(|x| -x);
            }
            let world_error = rotate(parent.rot, [2. * error[0], 2. * error[1], 2. * error[2]]);
            let velocity = sub(b.ang_vel, parent.ang_vel);
            j.torque = bounded(sub(scale(world_error, 45.), scale(velocity, 5.)), 80.);
        }
        Ok(out)
    }
}
fn validate(bodies: &[BodyInput]) -> Result<(), String> {
    if !(2..=32).contains(&bodies.len()) {
        return Err("unsupported body count".into());
    }
    for (i, b) in bodies.iter().enumerate() {
        let q = b.rot.iter().map(|x| x * x).sum::<f32>();
        if !b.mass.is_finite()
            || b.mass <= 0.
            || !finite(b.pos)
            || !finite(b.lin_vel)
            || !finite(b.ang_vel)
            || b.pos.iter().any(|x| x.abs() > 1_000_000.)
            || b.lin_vel.iter().any(|x| x.abs() > 100.)
            || b.ang_vel.iter().any(|x| x.abs() > 200.)
            || !q.is_finite()
            || (q - 1.).abs() > 0.01
            || (i == 0 && b.parent != -1)
            || (i > 0 && (b.parent < 0 || b.parent as usize >= i))
        {
            return Err("invalid body state or hierarchy".into());
        }
    }
    Ok(())
}
fn locals(b: &[BodyInput]) -> Vec<[f32; 4]> {
    b.iter()
        .map(|x| {
            if x.parent < 0 {
                x.rot
            } else {
                multiply(inverse(b[x.parent as usize].rot), x.rot)
            }
        })
        .collect()
}
fn finite(v: [f32; 3]) -> bool {
    v.into_iter().all(f32::is_finite)
}
fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn scale(v: [f32; 3], s: f32) -> [f32; 3] {
    v.map(|x| x * s)
}
fn length(v: [f32; 3]) -> f32 {
    v.iter().map(|x| x * x).sum::<f32>().sqrt()
}
fn unit(v: [f32; 3]) -> [f32; 3] {
    let n = length(v);
    if n > 1e-6 { scale(v, 1. / n) } else { [0.; 3] }
}
fn bounded(v: [f32; 3], cap: f32) -> [f32; 3] {
    let n = length(v);
    if n > cap { scale(v, cap / n) } else { v }
}
fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
fn inverse(q: [f32; 4]) -> [f32; 4] {
    [-q[0], -q[1], -q[2], q[3]]
}
pub(crate) fn multiply(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    [
        a[3] * b[0] + a[0] * b[3] + a[1] * b[2] - a[2] * b[1],
        a[3] * b[1] - a[0] * b[2] + a[1] * b[3] + a[2] * b[0],
        a[3] * b[2] + a[0] * b[1] - a[1] * b[0] + a[2] * b[3],
        a[3] * b[3] - a[0] * b[0] - a[1] * b[1] - a[2] * b[2],
    ]
}
fn rotate(q: [f32; 4], v: [f32; 3]) -> [f32; 3] {
    let p = multiply(multiply(q, [v[0], v[1], v[2], 0.]), inverse(q));
    [p[0], p[1], p[2]]
}
fn axis_angle(v: [f32; 3], angle: f32) -> [f32; 4] {
    let v = unit(v);
    if length(v) < 0.5 {
        return [0., 0., 0., 1.];
    };
    let s = (angle * 0.5).sin();
    [v[0] * s, v[1] * s, v[2] * s, (angle * 0.5).cos()]
}
