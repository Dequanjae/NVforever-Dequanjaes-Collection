//! Authored 21-part Delirium FOLLOW adapter. Host owns integration and hit impulses.
//! SI units, Z-up, rigid world quaternion xyzw; joint torques are WORLD Nm.
//! On Err the host MUST clear retained motors/forces. Dead is terminal until new().
//! shortcut: COM-midpoint anchors, authored inertia/capsules and missing-part
//! interpolation approximate the model; upgrade only when real geometry is exposed.
//! Concurrent Agents own their state and share one immutable authored definition.
//! Rebuilds may translate/rotate that layout; different layouts fail, not reuse slots.
//! Ceilings: 64 contacts, dt 1/240..=1/20 s, 1500 N/body, 80 Nm/body/joint.
//! Support geometry is a 0.7 m half-width patch per observed contact, not scene collision.
use crate::controller::BodyInput;
use delirium::{
    collision::Collision,
    nm::Agent,
    nmrs,
    prelude::{Mat3, Quat, Transform, Vec3},
    ragdoll::{Build, Limit, PartDef, Ragdoll},
};
use delirium_data::nm_asset::Joint;
use std::sync::Mutex;

#[derive(Clone, Copy, Debug)]
pub struct ContactInput {
    pub body: u16,
    pub point: [f32; 3],
    pub normal: [f32; 3],
    pub impulse: f32,
}
#[derive(Clone, Copy, Debug)]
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
pub use crate::controller::{Phase, BodyForce, JointTorque, FrameOutput};

const N: usize = 21;
const PARENT: [usize; N] = [
    0, 0, 1, 2, 0, 4, 5, 0, 7, 8, 9, 10, 11, 10, 13, 14, 15, 10, 17, 18, 19,
];
const NAMES: [&str; N] = [
    "Pelvis",
    "L_Thigh",
    "L_Calf",
    "L_Foot",
    "R_Thigh",
    "R_Calf",
    "R_Foot",
    "Spine",
    "Spine1",
    "Spine2",
    "Spine3",
    "Neck",
    "Head",
    "L_Clavicle",
    "L_UpperArm",
    "L_Forearm",
    "L_Hand",
    "R_Clavicle",
    "R_UpperArm",
    "R_Forearm",
    "R_Hand",
];
const MAX_CONTACTS: usize = 64;
const MAX_FORCE: f32 = 1500.0;
const MAX_TORQUE: f32 = 80.0;
const GET_UP: f32 = 2.0;
const STABLE: f32 = 0.5;
// shortcut: one compatible rig per process; isolate upstream definition slots before supporting different rigs.
static DEFINITION: Mutex<Option<Rig>> = Mutex::new(None);

#[derive(Clone)]
struct Node {
    a: usize,
    b: usize,
    t: f32,
    owner: usize,
}
#[derive(Clone)]
struct Rig {
    layout: Vec<(String, i32, f32)>,
    lengths: Vec<f32>,
    bind: Vec<Quat>,
    nodes: Vec<Node>,
    build: Build,
    asset: Vec<Joint>,
    partmat: Vec<[[f32; 3]; 4]>,
    links: Vec<Quat>,
    facing: Quat,
    up_in_root: Vec3,
}

pub struct Controller {
    rig: Rig,
    agent: Agent,
    native_reference: Vec<BodyInput>,
    ground_reference: crate::ground_reference::GroundReference,
    recovery_duration: f32,
    phase: Phase,
    stable: f32,
    recovery: f32,
    reaction: f32,
    pending_hit: Option<HitInput>,
    support_wait: f32,
    started: bool,
    dead: bool,
    failed: bool,
    #[cfg(test)]
    shots_applied: usize,
}
impl Controller {
    pub fn new(bodies: &[BodyInput]) -> Result<Self, String> {
        validate_bodies(bodies)?;
        let mut stored = DEFINITION
            .lock()
            .map_err(|_| "authored definition mutex poisoned")?;
        let rig = match &*stored {
            Some(rig) => {
                rig.check_layout(bodies, true)?;
                rig.clone()
            }
            None => Rig::author(bodies)?,
        };
        rig.install()?;
        if stored.is_none() {
            *stored = Some(rig.clone());
        }
        // Only definition publication is serialized; Agent/Character state is owned.
        drop(stored);
        let frames = rig.frames(bodies);
        let doll = Ragdoll::new(&rig.build, &frames, Vec3::ZERO);
        let agent = Agent::new(&rig.build, doll, rig.facing, 1.0);
        if agent.character().is_none() {
            return Err("Delirium did not construct its full Character".into());
        }
        Ok(Self {
            rig,
            agent,
            native_reference: bodies.to_vec(),
            ground_reference: Default::default(),
            recovery_duration: GET_UP,
            phase: Phase::Balancing,
            stable: 0.0,
            recovery: 0.0,
            reaction: 0.0,
            pending_hit: None,
            support_wait: 0.0,
            started: false,
            dead: false,
            failed: false,
            #[cfg(test)]
            shots_applied: 0,
        })
    }

    /// Accept only host-confirmed native animation, never modified physics feedback.
    pub fn set_animation_reference(&mut self, bodies: &[BodyInput]) -> Result<(), String> {
        validate_bodies(bodies)?;
        self.rig.check_layout(bodies, false)?;
        self.native_reference = bodies.to_vec();
        self.ground_reference.reset();
        Ok(())
    }

    pub fn set_recovery_duration(&mut self, duration: f32) -> Result<(), String> {
        if !duration.is_finite() || duration <= 0.0 || duration > 60.0 {
            return Err("invalid native get-up duration".into());
        }
        self.recovery_duration = duration;
        Ok(())
    }

    pub fn step(&mut self, input: FrameInput<'_>) -> Result<FrameOutput, String> {
        if self.failed {
            return Err("controller failed; clear host drives and rebuild".into());
        }
        let result = self.step_inner(input);
        if result.is_err() {
            self.agent.stop_all_behaviours();
            self.agent.doll.out.fill((Vec3::ZERO, Vec3::ZERO));
            self.agent.doll.ext_torque.fill(Vec3::ZERO);
            self.agent.doll.joint_torque.fill(Vec3::ZERO);
            self.pending_hit = None;
            self.failed = true;
        }
        result
    }

    fn step_inner(&mut self, f: FrameInput<'_>) -> Result<FrameOutput, String> {
        validate_frame(&f)?;
        self.rig.check_layout(f.bodies, false)?;
        let frames = self.rig.frames(f.bodies);
        self.sync(f.bodies, &frames);
        let world = contact_world(f.contacts);
        let mut flags = [0u8; N];
        for (i, n) in self.rig.nodes.iter().enumerate() {
            flags[i] = u8::from(f.contacts.iter().any(|c| c.body as usize == n.owner));
        }
        self.agent.doll.set_host_contacts(&flags);
        // Activation itself reads touch, before step_follow consumes host flags.
        for (t, flag) in self.agent.doll.touch.iter_mut().zip(flags) {
            *t = if flag != 0 { 0x20 } else { 0 };
        }
        // Powered rigs use actual contacts. Healthy animation and kinematic
        // get-up have none: capsule grounded is valid in those ownership modes.
        let supported = f.contacts.iter().any(|c|
            Vec3::from_array(c.normal).normalize().z > 0.45)
            || (matches!(self.phase,Phase::Balancing | Phase::Recovering | Phase::Suspended) && f.grounded);
        let root = &f.bodies[0];
        let upright = (quat(root) * self.rig.up_in_root).dot(Vec3::Z);
        let speed = f
            .bodies
            .iter()
            .map(|b| Vec3::from_array(b.lin_vel).length())
            .fold(0.0, f32::max);
        let spin = f
            .bodies
            .iter()
            .map(|b| Vec3::from_array(b.ang_vel).length())
            .fold(0.0, f32::max);
        // A nearly still body may retain small wrist/ankle contact jitter.
        // Require all linear speeds and the pelvis rotation to be quiet, while
        // still rejecting fast limb spin. Do not weaken input safety limits.
        let root_spin = Vec3::from_array(root.ang_vel).length();
        let quiet = supported && speed < 0.18 && root_spin < 0.35 && spin < 3.0;
        let low =
            frames[0].translation.z < frames[3].translation.z.max(frames[6].translation.z) + 0.35;
        let unsupported_fast = !supported && !f.grounded && Vec3::from_array(root.lin_vel).z < -0.6;
        // Model fall timers/flags do not prove a host fall, especially while
        // animated/anchored bodies have no physical contacts.
        let fallen = upright < 0.55 || low || unsupported_fast;
        self.dead |= f.dead;
        if self.dead {
            self.enter(Phase::Dead);
            return Ok(self.idle(f.bodies, true));
        }
        if f.suspended {
            self.enter(Phase::Suspended);
            return Ok(self.idle(f.bodies, false));
        }
        if self.phase == Phase::Suspended {
            self.enter(if fallen { Phase::Falling } else { Phase::Balancing });
            self.agent.fallen = false;
        }
        if let Some(hit) = f.hit {
            // Authored knockdown policy: a measured shove speed change this
            // large releases the anchored pelvis. Do not synthesize or replay
            // the engine's impact impulse; the host remains authoritative.
            // Authored 3 m/s policy keeps the observed 2 m/s pistol fixture upright;
            // measured loss of support/tilt can still cause a physical fall below it.
            if hit.delta_velocity >= 3.0
                && matches!(self.phase, Phase::Balancing | Phase::Reacting)
            {
                self.enter(Phase::Falling);
            }
            if matches!(self.phase, Phase::Settled | Phase::Recovering) {
                self.enter(Phase::Falling);
            } else if self.phase == Phase::Balancing {
                self.enter(Phase::Reacting);
            }
            self.stable = 0.0;
            self.reaction = 1.5;
            // Bootstrap may return for several host frames before real foot
            // contacts exist. Dispatch this latest hit only at an actual Agent step.
            self.pending_hit = Some(hit);
        }
        if matches!(self.phase, Phase::Balancing | Phase::Reacting) && fallen {
            self.enter(Phase::Falling);
        }
        match self.phase {
            Phase::Falling => {
                self.stable = if quiet && f.hit.is_none() {
                    self.stable + f.dt
                } else {
                    0.0
                };
                if self.stable >= STABLE {
                    self.enter(Phase::Settled);
                }
            }
            Phase::Settled => {
                if !quiet {
                    self.enter(Phase::Falling);
                } else {
                    self.enter(Phase::Recovering);
                }
            }
            Phase::Recovering => {
                // Host moves/blends the root only on entry, then feeds actual poses back.
                // These bodies are now KINEMATIC: their velocities describe
                // capsule placement and clip motion, not physical loss of balance.
                // Let the engine's 0.2s handoff finish before judging ground loss.
                self.recovery = (self.recovery + f.dt / self.recovery_duration).min(1.0);
                if !f.grounded && self.recovery * self.recovery_duration > 0.25 {
                    self.support_wait += f.dt;
                } else { self.support_wait = 0.0; }
                if self.support_wait > 0.15 {
                    self.enter(Phase::Falling);
                } else if self.recovery >= 1.0 && f.grounded && upright > 0.8 && !low && speed < 0.5 && spin < 1.0 {
                    self.enter(Phase::Balancing);
                    self.agent.fallen = false;
                }
            }
            _ => {}
        }
        if matches!(self.phase, Phase::Settled | Phase::Recovering) {
            return Ok(self.idle(f.bodies, self.phase == Phase::Settled));
        }
        if self.phase == Phase::Balancing {
            // Normal idle belongs to the game's animation, not authored balance.
            return Ok(self.idle(f.bodies,false));
        }
        if !self.started && self.phase == Phase::Reacting
            && !f.contacts.iter().any(|c| Vec3::from_array(c.normal).normalize().z > 0.45)
        {
            // On creation and after kinematic get-up, foot contacts do not exist
            // until the dynamic limbs receive a host physics step. Anchor the
            // root and clear drives while collecting REAL contact feedback.
            self.support_wait += f.dt;
            if self.support_wait > 0.75 { return Err("no support contacts after dynamic-limb startup".into()); }
            let mut out = self.idle(f.bodies, false);
            out.active = true;
            return Ok(out);
        }
        if !self.started {
            match self.phase {
                Phase::Balancing | Phase::Reacting => {
                    // stop_all_behaviours does not clear upstream private catch-fall
                    // state. Recreate the Agent, not its immutable global definition.
                    let doll = Ragdoll::new(&self.rig.build, &frames, Vec3::ZERO);
                    self.agent = Agent::new(&self.rig.build, doll, self.rig.facing, 1.0);
                    if self.agent.character().is_none() {
                        return Err("reset did not construct full Character".into());
                    }
                    self.sync(f.bodies, &frames);
                    self.agent.doll.set_host_contacts(&flags);
                    for (t, flag) in self.agent.doll.touch.iter_mut().zip(flags) {
                        *t = if flag != 0 { 0x20 } else { 0 };
                    }
                    self.agent
                        .body_balance_full(&self.rig.build, &world, Default::default());
                }
                Phase::Falling => self
                    .agent
                    .catch_fall_full(&self.rig.build, Default::default()),
                _ => {}
            }
            self.started = true;
        }
        if let Some(hit) = self.pending_hit.take() {
            let shot = self.shot(hit, &frames, f.bodies);
            self.agent.shot(shot);
            #[cfg(test)]
            { self.shots_applied += 1; }
            if self.phase == Phase::Balancing {
                self.phase = Phase::Reacting;
            }
        }
        // shortcut: last healthy native arm pose, not live aim during physical reactions.
        // Balance/shot behaviors retain lower-body authority; do not blend the legs away.
        let mut reference = self.native_reference.clone();
        let root_rotation = quat(&f.bodies[0]) * quat(&reference[0]).inverse();
        let reference_origin = Vec3::from_array(reference[0].pos);
        let current_origin = Vec3::from_array(f.bodies[0].pos);
        for body in &mut reference {
            body.pos = (current_origin + root_rotation * (Vec3::from_array(body.pos) - reference_origin)).to_array();
            body.rot = (root_rotation * quat(body)).normalize().to_array();
        }
        let mut host_frames: Vec<_> = reference.iter().map(|b| Transform {
            translation: Vec3::from_array(b.pos), rotation: quat(b), ..Default::default()
        }).collect();
        let feet = [self.rig.nodes[3].owner, self.rig.nodes[6].owner];
        let lift = self.ground_reference.apply(f.bodies, f.contacts, &mut host_frames, feet, f.dt)?;
        for (body, target) in reference.iter_mut().zip(host_frames) {
            body.pos = target.translation.to_array();
        }
        self.agent.incoming = self.rig.frames(&reference);
        // Uniform ground shift alone does not change joint angles. Use its measured
        // mismatch to free the arms for balance, not claim foot IK or physical lift.
        let support = f.contacts.iter().any(|c| feet.contains(&(c.body as usize))
            && Vec3::from_array(c.normal).normalize().z > 0.45);
        let weight = if self.phase == Phase::Reacting && support {
            0.35 * (1.0 - lift.abs() / 0.15).clamp(0.0, 1.0)
        } else { 0.0 };
        self.agent.set_active_pose(Some("ua"), weight, 5.0);
        self.agent
            .step_follow(&self.rig.build, &world, f.dt, &[], &[]);
        if self.agent.character().is_none() {
            return Err("full Delirium Character disappeared".into());
        }
        self.reaction = (self.reaction - f.dt).max(0.0);
        if self.phase == Phase::Reacting && self.reaction == 0.0 {
            self.enter(Phase::Balancing);
            return Ok(self.idle(f.bodies,false));
        }
        self.outputs(f.bodies, &frames)
    }

    /// Approximate native motor-servo mode: desired pose only, not Delirium wrenches.
    /// Targets are parent-relative host BONE rotations, never constraint frames.
    pub fn motor_targets(&self, bodies: &[BodyInput]) -> Result<Vec<crate::controller::MotorOutput>, String> {
        validate_bodies(bodies)?;
        self.rig.check_layout(bodies, false)?;
        if self.failed {
            return Err("controller failed; clear host drives and rebuild".into());
        }
        if self.dead || !self.started || !matches!(self.phase, Phase::Reacting | Phase::Falling) {
            return Ok(Vec::new());
        }
        let character = self.agent.character().ok_or("full Delirium Character disappeared")?;
        self.pose_motor_targets(bodies, character)
    }

    fn pose_motor_targets(&self, bodies: &[BodyInput], character: &nmrs::Character) -> Result<Vec<crate::controller::MotorOutput>, String> {
        let angles: Vec<_> = character.eff.iter().map(|e| e.desired).collect();
        if angles.len() != character.joints.len()
            || angles.iter().flatten().any(|v| !v.is_finite()) {
            return Err("invalid Delirium desired angles; clear host drives".into());
        }
        let frames = self.rig.frames(bodies);
        let desired = character.pose(&self.rig.build, frames[0], &angles);
        if desired.len() != N || desired.iter().any(|f| !f.rotation.is_finite()
            || (f.rotation.length_squared() - 1.0).abs() > 0.01) {
            return Err("invalid Delirium desired pose; clear host drives".into());
        }
        let mut world = vec![Quat::IDENTITY; bodies.len()];
        // Only direct nodes have a unique inverse; virtual axial/clavicle nodes
        // contribute through Character::pose's chain, not by averaging owners.
        for (k, n) in self.rig.nodes.iter().enumerate() {
            if n.a == n.b {
                // frames = host * bind^-1 * facing => host = frames * facing^-1 * bind.
                world[n.owner] = (desired[k].rotation * self.rig.facing.inverse()
                    * self.rig.bind[n.owner]).normalize();
            }
        }
        (1..bodies.len()).map(|i| {
            let p = bodies[i].parent as usize;
            let current = (quat(&bodies[p]).inverse() * quat(&bodies[i])).normalize();
            let mut target = (world[p].inverse() * world[i]).normalize();
            if current.dot(target) < 0.0 { target = -target; }
            // shortcut: cap pose error at 0.25 radians, not a torque/force equivalence;
            // retune native servo gains only against observed host physics.
            let angle = 2.0 * current.dot(target).clamp(0.0, 1.0).acos();
            target = current.slerp(target, (0.25 / angle.max(0.25)).min(1.0)).normalize();
            if !target.is_finite() {
                return Err("non-finite host motor target; clear host drives".into());
            }
            Ok(crate::controller::MotorOutput {
                body: i as u16, rot: target.to_array(),
                // Authored native servo settings, not effector torque conversion.
                stiffness: 30.0, damping: 6.0, max_torque: 20.0,
            })
        }).collect()
    }

    fn enter(&mut self, phase: Phase) {
        if self.phase == phase {
            return;
        }
        self.agent.stop_all_behaviours();
        self.agent.doll.out.fill((Vec3::ZERO, Vec3::ZERO));
        self.agent.doll.ext_torque.fill(Vec3::ZERO);
        self.agent.doll.joint_torque.fill(Vec3::ZERO);
        self.phase = phase;
        self.ground_reference.reset();
        if matches!(phase,Phase::Balancing | Phase::Settled | Phase::Recovering | Phase::Dead | Phase::Suspended) {
            self.pending_hit = None;
        }
        self.started = false;
        self.stable = 0.0;
        self.recovery = 0.0;
        self.support_wait = 0.0;
    }

    fn sync(&mut self, bodies: &[BodyInput], frames: &[Transform]) {
        for (i, n) in self.rig.nodes.iter().enumerate() {
            let a = &bodies[n.a];
            let b = &bodies[n.b];
            let v = Vec3::from_array(a.lin_vel).lerp(Vec3::from_array(b.lin_vel), n.t);
            let w = Vec3::from_array(a.ang_vel).lerp(Vec3::from_array(b.ang_vel), n.t);
            self.agent
                .doll
                .set_body(i, frames[i].translation, frames[i].rotation, v, w);
        }
    }

    fn shot(&self, hit: HitInput, frames: &[Transform], bodies: &[BodyInput]) -> delirium::nm::Shot {
        // Zero is the API's unknown-point sentinel. Current COM is an authored
        // wound-reach target only, not a fabricated measured impact or impulse.
        let point = Vec3::from_array(if hit.point == [0.0;3] { bodies[hit.body_part as usize].pos } else { hit.point });
        let body_part = self
            .rig
            .nodes
            .iter()
            .enumerate()
            .filter(|(_, n)| n.owner == hit.body_part as usize)
            .min_by(|(a, _), (b, _)| {
                frames[*a]
                    .translation
                    .distance_squared(point)
                    .total_cmp(&frames[*b].translation.distance_squared(point))
            })
            .map(|(i, _)| i)
            .unwrap_or(0);
        let direction = Vec3::from_array(hit.direction).normalize_or_zero();
        // Authored wound-reach policy only. No fallback bullet speed, spin, or impulse.
        delirium::nm::Shot {
            hit_point: point,
            body_part,
            normal: -direction,
            bullet_vel: direction * hit.delta_velocity,
            add_shock_spin: false,
            always_add_shock_spin: false,
            fling: false,
            use_catch_fall_on_fall: true,
            ..Default::default()
        }
    }

    fn idle(&self, bodies: &[BodyInput], root_dynamic: bool) -> FrameOutput {
        FrameOutput {
            phase: self.phase,
            joints: cleared_joints(bodies),
            forces: (0..bodies.len())
                .map(|i| BodyForce {
                    body: i as u16,
                    force: [0.0; 3],
                    torque: [0.0; 3],
                })
                .collect(),
            root_dynamic,
            recovery: self.recovery,
            active: false,
        }
    }

    fn outputs(&self, bodies: &[BodyInput], frames: &[Transform]) -> Result<FrameOutput, String> {
        let count = bodies.len();
        let mut force = vec![Vec3::ZERO; count];
        let mut external = vec![Vec3::ZERO; count];
        let mut internal = vec![Vec3::ZERO; count];
        for (i, n) in self.rig.nodes.iter().enumerate() {
            let (f, total_torque) = self.agent.doll.out[i];
            let t = self.agent.doll.ext_torque[i];
            if !f.is_finite() || !t.is_finite() || !total_torque.is_finite() {
                return Err("non-finite Agent wrench; clear all host drives".into());
            }
            force[n.owner] += f;
            external[n.owner] +=
                t + (frames[i].translation - Vec3::from_array(bodies[n.owner].pos)).cross(f);
            internal[n.owner] += total_torque - t;
        }
        // Contract canonical groups to host joints. Subtree sums recover each edge
        // torque without applying its parent reaction again as an external wrench.
        for i in (1..count).rev() {
            let t = internal[i];
            internal[bodies[i].parent as usize] += t;
        }
        let mut joints = cleared_joints(bodies);
        for joint in &mut joints {
            let torque = internal[joint.body as usize];
            if !torque.is_finite() {
                return Err("non-finite contracted joint torque".into());
            }
            joint.torque = torque.clamp_length_max(MAX_TORQUE).to_array();
        }
        if force
            .iter()
            .chain(&external)
            .chain(&internal)
            .any(|v| !v.is_finite())
        {
            return Err("non-finite aggregated Agent wrench".into());
        }
        let forces = (0..count)
            .map(|i| BodyForce {
                body: i as u16,
                force: force[i].clamp_length_max(MAX_FORCE).to_array(),
                torque: external[i].clamp_length_max(MAX_TORQUE).to_array(),
            })
            .collect();
        Ok(FrameOutput {
            phase: self.phase,
            joints,
            forces,
            root_dynamic: self.phase == Phase::Falling,
            recovery: 0.0,
            active: true,
        })
    }
}

impl Rig {
    fn check_layout(&self, bodies: &[BodyInput], check_geometry: bool) -> Result<(), String> {
        if bodies.len() != self.layout.len()
            || bodies
                .iter()
                .zip(&self.layout)
                // Host mass comes from inverse-mass round trips; one-ULP changes
                // across rig rebuilds are not a different authored character.
                .any(|(b, (n, p, m))| b.name != *n || b.parent != *p
                    || (b.mass - *m).abs() > 1e-5 * m.abs().max(1.0))
        {
            return Err(
                "authored Agent definition has different names, parents, ordering or masses".into(),
            );
        }
        if !check_geometry {
            return Ok(());
        }
        // COM spacing can vary during articulation; compare only on construction.
        for (i, b) in bodies.iter().enumerate().skip(1) {
            let d =
                Vec3::from_array(b.pos).distance(Vec3::from_array(bodies[b.parent as usize].pos));
            if (d - self.lengths[i]).abs() > 0.06 + self.lengths[i] * 0.35 {
                return Err("host geometry no longer matches authored definition".into());
            }
        }
        Ok(())
    }

    fn frames(&self, bodies: &[BodyInput]) -> Vec<Transform> {
        self.nodes
            .iter()
            .map(|n| {
                let a = &bodies[n.a];
                let b = &bodies[n.b];
                let qa = quat(a) * self.bind[n.a].inverse() * self.facing;
                let qb = quat(b) * self.bind[n.b].inverse() * self.facing;
                Transform::from_translation(
                    Vec3::from_array(a.pos).lerp(Vec3::from_array(b.pos), n.t),
                )
                .with_rotation(qa.slerp(qb, n.t).normalize())
            })
            .collect()
    }

    fn install(&self) -> Result<(), String> {
        let nm = self.build.nm;
        if delirium::nmdbm::logged_links().is_some() {
            return Err("NM_LINKS override conflicts with authored Agent".into());
        }
        let masses: Vec<f32> = self.build.parts.iter().map(|p| p.mass).collect();
        let matches = nmrs::ASSET[nm].get().is_none_or(|v| v == &self.asset)
            && nmrs::PARTS[nm].get().is_none_or(|v| v == &self.partmat)
            && nmrs::MASSES[nm].get().is_none_or(|v| v == &masses)
            && nmrs::SELF[nm].get().is_none_or(|v| v.is_empty())
            && delirium::nmdbm::DERIVED_LINKS[nm]
                .get()
                .is_none_or(|v| v == &self.links);
        if !matches {
            return Err("Delirium global slot already contains a different definition".into());
        }
        nmrs::set(
            nm,
            self.asset.clone(),
            self.partmat.clone(),
            masses.clone(),
            vec![],
        );
        let _ = delirium::nmdbm::DERIVED_LINKS[nm].set(self.links.clone());
        if nmrs::ASSET[nm].get() != Some(&self.asset)
            || nmrs::PARTS[nm].get() != Some(&self.partmat)
            || nmrs::MASSES[nm].get() != Some(&masses)
            || nmrs::SELF[nm].get().is_none_or(|v| !v.is_empty())
            || delirium::nmdbm::DERIVED_LINKS[nm].get() != Some(&self.links)
        {
            return Err("Delirium initializer raced with another definition".into());
        }
        Ok(())
    }

    fn author(bodies: &[BodyInput]) -> Result<Self, String> {
        let mut direct = [None; N];
        for (i, b) in bodies.iter().enumerate() {
            // NVForever's generated humanoid rig uses NonAccum as its hip
            // physics root: measured thighs and spine are direct children.
            // Do not grant this alias to non-root bones or arbitrary names.
            let k = if i == 0 && b.parent == -1 && b.name.eq_ignore_ascii_case("Bip01 NonAccum") {
                0
            } else {
                role(&b.name).ok_or_else(|| format!("unsupported humanoid body name: {}", b.name))?
            };
            if direct[k].replace(i).is_some() {
                return Err("duplicate anatomical role".into());
            }
        }
        if direct[0] != Some(0) {
            return Err("host root must be the pelvis or validated NonAccum hip proxy".into());
        }
        for k in [0, 1, 2, 3, 4, 5, 6, 12, 14, 15, 16, 18, 19, 20] {
            if direct[k].is_none() {
                return Err(format!("missing required body {}", NAMES[k]));
            }
        }
        if direct[7..11].iter().all(Option::is_none) {
            return Err("at least one actual spine body required".into());
        }
        let node = |i| Node {
            a: i,
            b: i,
            t: 0.0,
            owner: i,
        };
        let mut nodes: Vec<Node> = direct.iter().map(|i| node(i.unwrap_or(0))).collect();
        // Fill only missing axial bones from their actual adjacent anatomical positions.
        for k in 7..12 {
            if direct[k].is_some() {
                continue;
            }
            let lo = (7..k).rev().find(|&j| direct[j].is_some()).unwrap_or(0);
            let hi = (k + 1..=12).find(|&j| direct[j].is_some()).unwrap();
            let rank = |j: usize| if j == 0 { 6 } else { j };
            let a = direct[lo].unwrap();
            let b = direct[hi].unwrap();
            nodes[k] = Node {
                a,
                b,
                t: (rank(k) - rank(lo)) as f32 / (rank(hi) - rank(lo)) as f32,
                owner: a,
            };
        }
        for (clav, arm) in [(13, 14), (17, 18)] {
            if direct[clav].is_none() {
                let chest = nodes[10].clone();
                let a = chest.owner;
                let b = direct[arm].unwrap();
                nodes[clav] = Node {
                    a,
                    b,
                    t: 0.45,
                    owner: a,
                };
            }
        }
        // A contracted canonical edge must be exactly one host edge, not a guess
        // across unrelated bones. Also catches extras and unsupported parent trees.
        for k in 1..N {
            let child = nodes[k].owner;
            let parent = nodes[PARENT[k]].owner;
            if child != parent && bodies[child].parent != parent as i32 {
                return Err(format!("unsupported host ancestry at {}", NAMES[k]));
            }
        }
        let root_pos = Vec3::from_array(bodies[0].pos);
        let left = Vec3::from_array(bodies[direct[1].unwrap()].pos);
        let right = Vec3::from_array(bodies[direct[4].unwrap()].pos);
        let side = Vec3::new(right.x - left.x, right.y - left.y, 0.0).normalize_or_zero();
        if side.length_squared() < 0.9 {
            return Err("cannot infer pelvis facing from coincident thighs".into());
        }
        let facing =
            Quat::from_mat3(&Mat3::from_cols(side, Vec3::Z.cross(side), Vec3::Z)).normalize();
        let up_in_root = quat(&bodies[0]).inverse() * Vec3::Z;
        let mut rig = Self {
            layout: bodies
                .iter()
                .map(|b| (b.name.clone(), b.parent, b.mass))
                .collect(),
            lengths: bodies
                .iter()
                .map(|b| {
                    if b.parent < 0 {
                        0.0
                    } else {
                        Vec3::from_array(b.pos)
                            .distance(Vec3::from_array(bodies[b.parent as usize].pos))
                    }
                })
                .collect(),
            bind: bodies.iter().map(quat).collect(),
            nodes,
            build: Build {
                parts: vec![],
                nm: 0,
                fitted: true,
            },
            asset: vec![],
            partmat: vec![],
            links: vec![Quat::from_rotation_x(std::f32::consts::FRAC_PI_2); N],
            facing,
            up_in_root,
        };
        let frames = rig.frames(bodies);
        let local: Vec<Vec3> = frames
            .iter()
            .map(|f| facing.inverse() * (f.translation - root_pos))
            .collect();
        if local[12].z < 0.35 || local[3].z > -0.25 || local[6].z > -0.25 {
            return Err("construct authored Agent from an upright humanoid pose".into());
        }
        let asset_v = |v: Vec3| [-v.x, -v.y, v.z];
        // nmrs asset_frame(true) = S * R^T; choose it equal to link, so
        // zero_pose = asset_frame(true) * link^-1 = identity, without GTA data.
        let s = Mat3::from_diagonal(Vec3::new(-1.0, -1.0, 1.0));
        let matrix = (s * Mat3::from_quat(rig.links[0])).transpose();
        let columns = [
            matrix.x_axis.to_array(),
            matrix.y_axis.to_array(),
            matrix.z_axis.to_array(),
        ];
        for k in 0..N {
            let owner = rig.nodes[k].owner;
            let shares = rig.nodes.iter().filter(|n| n.owner == owner).count() as f32;
            let mass = bodies[owner].mass / shares;
            let p = PARENT[k];
            let pivot = if k == 0 {
                local[0]
            } else {
                (local[p] + local[k]) * 0.5
            };
            let half = if k == 0 {
                0.12
            } else {
                (local[p].distance(local[k]) * 0.25).clamp(0.025, 0.3)
            };
            rig.build.parts.push(PartDef {
                bone: k,
                parent: if k == 0 { None } else { Some(p) },
                mass,
                radius: 0.045,
                half,
                offset: Transform::IDENTITY,
                rest: Quat::IDENTITY,
                anchor_parent: pivot - local[p],
                anchor: pivot - local[k],
                limit: Limit::Cone {
                    swing: 1.5,
                    twist: 1.2,
                },
                lower: (1..=6).contains(&k),
                reach: matches!(k, 16 | 20),
                name: NAMES[k].into(),
                bind: Quat::IDENTITY,
                boxed: None,
                inertia: Vec3::ZERO,
                size: 1.0,
                heft: 1.0,
                grown: 1.0,
                limit_turn: Quat::IDENTITY,
                body_limit: None,
            });
            rig.partmat
                .push([columns[0], columns[1], columns[2], asset_v(local[k])]);
            if k > 0 {
                let hinge = matches!(k, 2 | 5 | 15 | 19);
                let limits = if hinge {
                    [(-0.15, 2.5), (0.0, 0.0), (0.0, 0.0)]
                } else {
                    [(-1.2, 1.2), (-1.2, 1.2), (-1.0, 1.0)]
                };
                rig.asset.push(Joint {
                    name: NAMES[k].into(),
                    index: (k - 1) as u32,
                    three: !hinge,
                    pos: asset_v(pivot),
                    twist_axis: asset_v(if hinge { Vec3::X } else { Vec3::Z }),
                    lean_axis: asset_v(Vec3::X),
                    limits,
                    flip: [false; 3],
                    muscle_stiffness: 10.0,
                    damping: 1.0,
                    strength: 100.0,
                    max_torque: [80.0; 2],
                });
            }
        }
        Ok(rig)
    }
}

fn role(name: &str) -> Option<usize> {
    let n = name.to_ascii_lowercase();
    let n = n
        .strip_prefix("bip01 ")
        .or_else(|| n.strip_prefix("bip01_"))
        .unwrap_or(&n);
    let compact: String = n.chars().filter(|c| *c != ' ' && *c != '_').collect();
    Some(match compact.as_str() {
        "pelvis" => 0,
        "lthigh" => 1,
        "lcalf" => 2,
        "lfoot" => 3,
        "rthigh" => 4,
        "rcalf" => 5,
        "rfoot" => 6,
        "spine" => 7,
        "spine1" => 8,
        "spine2" => 9,
        "spine3" => 10,
        "neck" | "neck1" => 11,
        "head" => 12,
        "lclavicle" => 13,
        "lupperarm" => 14,
        "lforearm" => 15,
        "lhand" => 16,
        "rclavicle" => 17,
        "rupperarm" => 18,
        "rforearm" => 19,
        "rhand" => 20,
        _ => return None,
    })
}
fn quat(b: &BodyInput) -> Quat {
    Quat::from_array(b.rot).normalize()
}
fn bounded(v: &[f32], max: f32) -> bool {
    v.iter().all(|x| x.is_finite() && x.abs() <= max)
}
fn validate_bodies(bodies: &[BodyInput]) -> Result<(), String> {
    if !(15..=21).contains(&bodies.len()) {
        return Err("expected 15..=21 supported humanoid bodies".into());
    }
    for (i, b) in bodies.iter().enumerate() {
        if b.name.is_empty()
            || b.name.len() > 128
            || bodies[..i]
                .iter()
                .any(|a| a.name.eq_ignore_ascii_case(&b.name))
            || (i == 0 && b.parent != -1)
            || (i > 0 && (b.parent < 0 || b.parent as usize >= i))
        {
            return Err(format!("invalid name or parent-first topology at {i}"));
        }
        let norm: f32 = b.rot.iter().map(|x| x * x).sum();
        if !b.mass.is_finite()
            || !(0.1..=200.0).contains(&b.mass)
            || !bounded(&b.pos, 1e6)
            || !bounded(&b.lin_vel, 100.0)
            || !bounded(&b.ang_vel, 100.0)
            || !norm.is_finite()
            || (norm - 1.0).abs() > 0.01
            || Vec3::from_array(b.pos).distance(Vec3::from_array(bodies[0].pos)) > 5.0
        {
            return Err(format!("non-finite or out-of-bounds body state at {i}: mass={} pos={:?} linear={:?} angular={:?} quaternion_norm={norm}", b.mass, b.pos, b.lin_vel, b.ang_vel));
        }
    }
    Ok(())
}
fn validate_frame(f: &FrameInput<'_>) -> Result<(), String> {
    validate_bodies(f.bodies)?;
    if !f.dt.is_finite() || !(1.0 / 240.0..=1.0 / 20.0).contains(&f.dt) {
        return Err("dt must be 1/240..=1/20 seconds; substep longer host frames".into());
    }
    if f.contacts.len() > MAX_CONTACTS {
        return Err("too many support contacts (maximum 64)".into());
    }
    for c in f.contacts {
        let normal = Vec3::from_array(c.normal).length_squared();
        if c.body as usize >= f.bodies.len()
            || !bounded(&c.point, 1e6)
            || !normal.is_finite()
            || !(0.5..=1.5).contains(&normal)
            || !c.impulse.is_finite()
            || !(0.0..=1e5).contains(&c.impulse)
            || Vec3::from_array(c.point).distance(Vec3::from_array(f.bodies[c.body as usize].pos))
                > 3.0
        {
            return Err("invalid contact body, point, normal or impulse".into());
        }
    }
    if let Some(h) = f.hit {
        if h.body_part as usize >= f.bodies.len()
            || !bounded(&h.point, 1e6)
            || !bounded(&h.direction, 1e4)
            || !h.delta_velocity.is_finite()
            || !(0.0..=100.0).contains(&h.delta_velocity)
            // Pinned HitTaken uses an all-zero point as unknown, not world origin.
            || (h.point != [0.0;3] && Vec3::from_array(h.point)
                .distance(Vec3::from_array(f.bodies[h.body_part as usize].pos)) > 3.0)
        {
            return Err("invalid hit state or host-body index".into());
        }
    }
    Ok(())
}
fn cleared_joints(bodies: &[BodyInput]) -> Vec<JointTorque> {
    (1..bodies.len()).map(|i| JointTorque { body: i as u16, torque: [0.0;3] }).collect()
}
fn contact_world(contacts: &[ContactInput]) -> Collision {
    let mut world = Collision::default();
    // Local oriented support patches, not an invented infinite horizontal plane.
    let mut positions = Vec::with_capacity(contacts.len() * 4);
    let mut triangles = Vec::with_capacity(contacts.len() * 2);
    for c in contacts {
        let p = Vec3::from_array(c.point);
        let n = Vec3::from_array(c.normal).normalize();
        let u = n.any_orthonormal_vector() * 0.7;
        let v = n.cross(u);
        let k = positions.len() as u32;
        positions.extend([p - u - v, p + u - v, p + u + v, p - u + v].map(|v| v.to_array()));
        triangles.extend([[k, k + 1, k + 2], [k, k + 2, k + 3]]);
    }
    if !triangles.is_empty() {
        world.add(&positions, &triangles, &vec![0; triangles.len()]);
    }
    world
}

#[cfg(test)]
mod tests {
    use super::*;
    // All global-slot checks share one test, because the upstream slots cannot reset.
    fn humanoid() -> Vec<BodyInput> {
        humanoid_missing(&[9, 10, 11])
    }
    fn humanoid_missing(missing: &[usize]) -> Vec<BodyInput> {
        let positions = [
            [0., 0., 1.0],
            [-0.12, 0., 0.78],
            [-0.12, 0., 0.43],
            [-0.12, -0.08, 0.08],
            [0.12, 0., 0.78],
            [0.12, 0., 0.43],
            [0.12, -0.08, 0.08],
            [0., 0., 1.15],
            [0., 0., 1.36],
            [0., 0., 1.45],
            [0., 0., 1.5],
            [0., 0., 1.57],
            [0., 0., 1.72],
            [-0.15, 0., 1.45],
            [-0.34, 0., 1.38],
            [-0.52, 0., 1.2],
            [-0.64, 0., 1.02],
            [0.15, 0., 1.45],
            [0.34, 0., 1.38],
            [0.52, 0., 1.2],
            [0.64, 0., 1.02],
        ];
        let keep: Vec<usize> = (0..N).filter(|i| !missing.contains(i)).collect();
        keep.iter()
            .map(|&k| {
                let mut p = PARENT[k];
                while k > 0 && !keep.contains(&p) {
                    p = PARENT[p];
                }
                BodyInput {
                    name: format!("Bip01 {}", NAMES[k].replace('_', " ")),
                    parent: if k == 0 {
                        -1
                    } else {
                        keep.iter().position(|&i| i == p).unwrap() as i32
                    },
                    mass: if k == 0 { 12.0 } else { 3.0 },
                    pos: positions[k],
                    rot: Quat::IDENTITY.to_array(),
                    lin_vel: [0.; 3],
                    ang_vel: [0.; 3],
                }
            })
            .collect()
    }
    fn support(b: &[BodyInput]) -> Vec<ContactInput> {
        ["Bip01 L Foot", "Bip01 R Foot"]
            .map(|n| {
                let i = b.iter().position(|b| b.name == n).unwrap();
                let mut p = b[i].pos;
                p[2] -= 0.08;
                ContactInput {
                    body: i as u16,
                    point: p,
                    normal: [0., 0., 1.],
                    impulse: 1.0,
                }
            })
            .to_vec()
    }
    fn frame<'a>(b: &'a [BodyInput], c: &'a [ContactInput]) -> FrameInput<'a> {
        FrameInput {
            bodies: b,
            contacts: c,
            hit: None,
            dt: 1.0 / 60.0,
            dead: false,
            suspended: false,
            grounded: true,
        }
    }
    fn finite(out: &FrameOutput) {
        assert!(out.recovery.is_finite() && (0.0..=1.0).contains(&out.recovery));
        for j in &out.joints {
            assert!(Vec3::from_array(j.torque).is_finite());
            assert!(Vec3::from_array(j.torque).length() <= MAX_TORQUE + 0.001);
        }
        for f in &out.forces {
            assert!(Vec3::from_array(f.force).is_finite());
            assert!(Vec3::from_array(f.torque).is_finite());
            assert!(Vec3::from_array(f.force).length() <= MAX_FORCE + 0.01);
            assert!(Vec3::from_array(f.torque).length() <= MAX_TORQUE + 0.01);
        }
    }
    fn cleared(out: &FrameOutput) {
        assert!(!out.active);
        assert!(
            out.joints.iter().all(|j| j.torque == [0.0;3])
        );
        assert!(
            out.forces
                .iter()
                .all(|f| f.force == [0.0; 3] && f.torque == [0.0; 3])
        );
    }
    #[test]
    fn full_agent_follow_and_lifecycle() {
        // Legacy controller tests require empty slots. Exercise the immutable
        // Agent globals in a fresh native test process instead of polluting them.
        if std::env::var_os("NVF_AGENT_TEST_CHILD").is_none() {
            let output = std::process::Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "agent_controller::tests::full_agent_follow_and_lifecycle",
                    "--nocapture",
                ])
                .env("NVF_AGENT_TEST_CHILD", "1")
                .output()
                .unwrap();
            eprint!("{}", String::from_utf8_lossy(&output.stderr));
            assert!(
                output.status.success(),
                "{}",
                String::from_utf8_lossy(&output.stdout)
            );
            return;
        }
        let bodies = humanoid();
        assert_eq!(bodies.len(), 18);
        let contacts = support(&bodies);
        let mut ctl = Controller::new(&bodies).unwrap();
        assert!(ctl.agent.character().is_some());
        ctl.set_animation_reference(&bodies).unwrap();
        assert_eq!(ctl.rig.frames(&ctl.native_reference).len(), N);
        assert!(ctl.set_recovery_duration(f32::NAN).is_err());
        ctl.set_recovery_duration(3.25).unwrap();
        assert_eq!(ctl.recovery_duration, 3.25);
        ctl.set_recovery_duration(GET_UP).unwrap();
        assert_eq!(ctl.agent.character().unwrap().joints.len(), 20);
        assert!((ctl.agent.doll.mass() - bodies.iter().map(|b| b.mass).sum::<f32>()).abs() < 1e-4);
        assert!(Controller::new(&bodies).is_ok());
        let out = ctl.step(frame(&bodies, &contacts)).unwrap();
        finite(&out);
        eprintln!(
            "initial phase {:?}, character=true, joints={}, forces={}",
            out.phase,
            out.joints.len(),
            out.forces.len()
        );
        assert_eq!(out.phase, Phase::Balancing);
        assert!(!out.root_dynamic);
        cleared(&out);
        assert!(!ctl.started);
        assert_eq!(out.joints.len(), 17);
        assert_eq!(out.forces.len(), 18);
        // Healthy kinematic animation publishes no physical support contacts.
        for _ in 0..180 {
            let out = ctl.step(frame(&bodies,&[])).unwrap();
            assert_eq!(out.phase,Phase::Balancing);
            assert!(!out.root_dynamic);
            cleared(&out);
            assert!(!ctl.started);
            assert!(ctl.agent.doll.out.iter().all(|v| *v == (Vec3::ZERO,Vec3::ZERO)));
        }
        let i = bodies
            .iter()
            .position(|b| b.name == "Bip01 L Hand")
            .unwrap();
        // Observe actual Agent::shot dispatch, not just phase/timer changes.
        let mut weak = frame(&bodies,&[]);
        weak.hit = Some(HitInput {point:bodies[i].pos,direction:[1.0,0.0,0.0],delta_velocity:0.5,body_part:i as u8});
        let out = ctl.step(weak).unwrap();
        assert_eq!(out.phase,Phase::Reacting);
        assert!(out.active && !out.root_dynamic);
        assert!(!ctl.started);
        assert_eq!(ctl.shots_applied,0);
        let out = ctl.step(frame(&bodies,&[])).unwrap();
        assert!(out.active && !out.root_dynamic);
        assert_eq!(ctl.shots_applied,0);
        let out = ctl.step(frame(&bodies,&contacts)).unwrap();
        assert!(out.active && !out.root_dynamic);
        assert!(ctl.started && ctl.agent.character().is_some());
        assert_eq!(ctl.agent.incoming.len(), N, "native reference survives Agent recreation");
        assert_eq!(ctl.shots_applied,1,"queued weak hit must reach full Agent once support arrives");
        ctl.step(frame(&bodies,&contacts)).unwrap();
        assert_eq!(ctl.shots_applied,1,"queued hit must not replay");
        // A model-only fallen flag cannot override upright measured/capsule feedback.
        ctl.agent.fallen = true;
        let out = ctl.step(frame(&bodies,&[])).unwrap();
        assert_eq!(out.phase,Phase::Reacting);
        assert!(out.active && !out.root_dynamic);
        let fs = ctl.rig.frames(&bodies);
        let unknown = HitInput {point:[0.0;3],direction:[0.0;3],delta_velocity:0.0,body_part:i as u8};
        let shot = ctl.shot(unknown,&fs,&bodies);
        assert_eq!(shot.hit_point,Vec3::from_array(bodies[i].pos),"unknown impact uses only an authored wound-reach target at current body COM");
        assert_eq!(shot.bullet_vel,Vec3::ZERO);
        assert_eq!(shot.normal,Vec3::ZERO);
        let mut moved_hit_bodies = bodies.clone();
        for b in &mut moved_hit_bodies { b.pos[0] += 10.0; }
        let moved_shot = ctl.shot(unknown,&ctl.rig.frames(&moved_hit_bodies),&moved_hit_bodies);
        assert_eq!(moved_shot.hit_point,Vec3::from_array(moved_hit_bodies[i].pos));
        assert_eq!(moved_shot.bullet_vel,Vec3::ZERO);
        assert!(!shot.add_shock_spin && !shot.always_add_shock_spin && !shot.fling);
        for d in [
            [1., 0., 0.],
            [-1., 0., 0.],
            [0., 1., 0.],
            [0., 0., 1.],
            [0., 0., 0.],
        ] {
            let hit = HitInput {
                point: bodies[i].pos,
                direction: d,
                delta_velocity: 2.0,
                body_part: i as u8,
            };
            let shot = ctl.shot(hit, &fs, &bodies);
            assert_eq!(shot.body_part, 16);
            assert_eq!(shot.bullet_vel, Vec3::from_array(d) * 2.0);
            assert_eq!(shot.normal, -Vec3::from_array(d));
            assert!(!shot.add_shock_spin);
            let mut f = frame(&bodies, &contacts);
            f.hit = Some(HitInput { delta_velocity: 0.5, ..hit });
            finite(&ctl.step(f).unwrap());
        }
        let mut f = frame(&bodies, &contacts);
        f.hit = Some(HitInput {
            point: bodies[i].pos,
            direction: [-1., 0., 0.],
            delta_velocity: 2.0,
            body_part: i as u8,
        });
        let out = ctl.step(f).unwrap();
        finite(&out);
        assert_eq!(out.phase, Phase::Reacting);
        for _ in 0..120 {
            finite(&ctl.step(frame(&bodies, &contacts)).unwrap());
        }
        assert_eq!(ctl.phase, Phase::Balancing);
        let out = ctl.step(frame(&bodies,&[])).unwrap();
        cleared(&out);
        assert!(!out.root_dynamic && !ctl.started);
        assert!(ctl.pending_hit.is_none());
        assert!(ctl.agent.doll.out.iter().all(|v| *v == (Vec3::ZERO,Vec3::ZERO)));
        let mut strong = frame(&bodies, &contacts);
        strong.hit = Some(HitInput { point: bodies[i].pos, direction: [-1.0,0.0,0.0], delta_velocity: 3.5, body_part: i as u8 });
        let shots = ctl.shots_applied;
        let out = ctl.step(strong).unwrap();
        assert_eq!(out.phase, Phase::Falling);
        assert!(out.root_dynamic);
        assert_eq!(ctl.shots_applied,shots+1);
        assert!(ctl.agent.character().is_some());
        // Scripted real host feedback, not a second internally integrated world.
        let turn = Quat::from_rotation_y(std::f32::consts::FRAC_PI_2);
        let mut prone = bodies.clone();
        let origin = Vec3::from_array(bodies[0].pos);
        for b in &mut prone {
            b.pos = (turn * (Vec3::from_array(b.pos) - origin) + Vec3::new(0., 0., 0.2)).to_array();
            b.rot = turn.to_array();
        }
        // Persistent low-inertia wrist jitter must not prevent safe settlement.
        prone.last_mut().unwrap().ang_vel = [0.0, 0.0, 0.8];
        let prone_contacts = support(&prone);
        let out = ctl.step(frame(&prone, &prone_contacts)).unwrap();
        finite(&out);
        assert_eq!(out.phase, Phase::Falling);
        assert!(out.root_dynamic);
        for _ in 0..20 {
            let out = ctl.step(frame(&prone, &prone_contacts)).unwrap();
            assert_eq!(out.phase, Phase::Falling);
        }
        let mut moving = prone.clone();
        moving[0].lin_vel = [0.3, 0., 0.];
        assert_eq!(
            ctl.step(frame(&moving, &prone_contacts)).unwrap().phase,
            Phase::Falling
        );
        for _ in 0..20 {
            assert_eq!(
                ctl.step(frame(&prone, &prone_contacts)).unwrap().phase,
                Phase::Falling
            );
        }
        let mut settled = false;
        for _ in 0..15 {
            let o = ctl.step(frame(&prone, &prone_contacts)).unwrap();
            finite(&o);
            if o.phase == Phase::Settled {
                settled = true;
                cleared(&o);
                break;
            }
        }
        assert!(settled);
        let out = ctl.step(frame(&prone, &prone_contacts)).unwrap();
        assert_eq!(out.phase, Phase::Recovering);
        assert!(!out.root_dynamic);
        cleared(&out);
        let mut warp = prone.clone();
        warp[0].lin_vel = [3.0,0.0,0.0];
        let mut handoff = frame(&warp, &[]);
        handoff.grounded = false;
        assert_eq!(ctl.step(handoff).unwrap().phase, Phase::Recovering);
        for _ in 0..130 {
            let o = ctl.step(frame(&prone, &prone_contacts)).unwrap();
            finite(&o);
            assert_eq!(o.phase, Phase::Recovering);
        }
        assert_eq!(ctl.recovery, 1.0); // time alone cannot assert a successful get-up.
        let out = ctl.step(frame(&bodies, &[])).unwrap();
        finite(&out);
        assert_eq!(out.phase, Phase::Balancing);
        cleared(&out);
        assert!(!out.root_dynamic && !ctl.started);
        for _ in 0..120 {
            let out = ctl.step(frame(&bodies,&[])).unwrap();
            assert_eq!(out.phase,Phase::Balancing);
            cleared(&out);
            assert!(!out.root_dynamic && !ctl.started);
        }
        let mut suspended = frame(&bodies, &contacts);
        suspended.suspended = true;
        let out = ctl.step(suspended).unwrap();
        assert_eq!(out.phase, Phase::Suspended);
        cleared(&out);
        let out = ctl.step(frame(&bodies, &contacts)).unwrap();
        assert_eq!(out.phase, Phase::Balancing);
        finite(&out);
        let mut dead = frame(&prone, &prone_contacts);
        dead.dead = true;
        let out = ctl.step(dead).unwrap();
        assert_eq!(out.phase, Phase::Dead);
        cleared(&out);
        for _ in 0..200 {
            let o = ctl.step(frame(&bodies, &contacts)).unwrap();
            assert_eq!(o.phase, Phase::Dead);
            assert_eq!(o.recovery, 0.0);
            cleared(&o);
        }
        drop(ctl);
        let mut ctl = Controller::new(&bodies).unwrap();
        let mut bad = frame(&bodies, &contacts);
        bad.dt = f32::NAN;
        ctl.agent.doll.joint_torque.fill(Vec3::ONE);
        assert!(ctl.step(bad).is_err());
        assert!(ctl.failed);
        assert!(ctl.agent.doll.out.iter().all(|v| *v == (Vec3::ZERO,Vec3::ZERO)));
        assert!(ctl.agent.doll.ext_torque.iter().chain(&ctl.agent.doll.joint_torque).all(|v| *v == Vec3::ZERO));
        assert!(ctl.step(frame(&bodies, &contacts)).is_err());
        drop(ctl);
        let mut ctl = Controller::new(&bodies).unwrap();
        let mut no_ground_flag = frame(&bodies, &[]);
        no_ground_flag.grounded = false;
        let out = ctl.step(no_ground_flag).unwrap();
        assert_eq!(out.phase,Phase::Balancing);
        cleared(&out);
        let mut airborne_bodies = bodies.clone();
        airborne_bodies[0].lin_vel[2] = -1.0;
        let mut airborne = frame(&airborne_bodies, &[]);
        airborne.grounded = false;
        let out = ctl.step(airborne).unwrap();
        assert_eq!(out.phase, Phase::Falling);
        assert!(out.root_dynamic);
        finite(&out);
        drop(ctl);
        let mut changed = bodies.clone();
        changed[1].mass += 1.;
        assert!(Controller::new(&changed).is_err());
        let mut moved = bodies.clone();
        for b in &mut moved {
            b.pos[0] += 10.;
        }
        assert!(Controller::new(&moved).is_ok());
        let mut ctl = Controller::new(&bodies).unwrap();
        // Unit fixture isolates the output contract: one joint torque/reaction,
        // one external torque and a virtual-part force translated to host COM.
        ctl.agent.doll.out.fill((Vec3::ZERO, Vec3::ZERO));
        ctl.agent.doll.ext_torque.fill(Vec3::ZERO);
        ctl.agent.doll.out[16].1 = Vec3::X * 3.0 + Vec3::Y * 4.0;
        ctl.agent.doll.out[15].1 = -Vec3::X * 3.0;
        ctl.agent.doll.ext_torque[16] = Vec3::Y * 4.0;
        ctl.agent.doll.out[9].0 = Vec3::X * 10.0;
        let frames = ctl.rig.frames(&bodies);
        let out = ctl.outputs(&bodies, &frames).unwrap();
        finite(&out);
        let hand = ctl.rig.nodes[16].owner;
        assert_eq!(out.forces[hand].torque, [0., 4., 0.]);
        let joint = out.joints.iter().find(|j| j.body as usize == hand).unwrap();
        assert_eq!(joint.torque, [3.0,0.0,0.0]);
        let mut turned = bodies.clone();
        for b in &mut turned { b.rot = Quat::from_rotation_z(0.7).to_array(); }
        let turned_out = ctl.outputs(&turned,&ctl.rig.frames(&turned)).unwrap();
        assert_eq!(turned_out.joints.iter().find(|j| j.body as usize == hand).unwrap().torque, joint.torque);
        let forearm = ctl.rig.nodes[15].owner;
        assert_eq!(out.joints.iter().find(|j| j.body as usize == forearm).unwrap().torque, [0.0;3]);
        let owner = ctl.rig.nodes[9].owner;
        let moment =
            (frames[9].translation - Vec3::from_array(bodies[owner].pos)).cross(Vec3::X * 10.);
        assert!((Vec3::from_array(out.forces[owner].torque) - moment).length() < 1e-5);
        ctl.agent.doll.out[9].0 = Vec3::splat(f32::NAN);
        assert!(ctl.outputs(&bodies, &frames).is_err());
    }
    #[test]
    fn real_agents_own_pose_shots_and_terminal_state() {
        if std::env::var_os("NVF_MULTI_PRIVATE_CHILD").is_none() {
            let output = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "agent_controller::tests::real_agents_own_pose_shots_and_terminal_state", "--nocapture"])
                .env("NVF_MULTI_PRIVATE_CHILD", "1").output().unwrap();
            assert!(output.status.success(), "{}\n{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
            return;
        }
        let a = humanoid();
        let mut b = a.clone();
        for body in &mut b { body.pos[0] += 10.0; }
        let ac = support(&a);
        let bc = support(&b);
        let mut first = Controller::new(&a).unwrap();
        let mut second = Controller::new(&b).expect("second actual Delirium Agent");
        assert!(first.agent.character().is_some() && second.agent.character().is_some());
        assert_ne!(first.agent.character().unwrap() as *const _, second.agent.character().unwrap() as *const _);
        let pose = |ctl: &Controller| ctl.agent.doll.frames()
            .map(|f| (f.translation.to_array(), f.rotation.to_array())).collect::<Vec<_>>();
        let second_pose = pose(&second);
        let second_rng = second.agent.character().unwrap().rng;
        let mut animated = a.clone();
        animated.last_mut().unwrap().rot = Quat::from_rotation_y(0.3).to_array();
        first.set_animation_reference(&animated).unwrap();
        let hit = HitInput {point:a[0].pos, direction:[1.0,0.0,0.0], delta_velocity:0.5, body_part:0};
        let mut f = frame(&a, &[]);
        f.hit = Some(hit);
        first.step(f).unwrap();
        assert!(first.pending_hit.is_some());
        assert!(second.pending_hit.is_none());
        assert_eq!((first.shots_applied, second.shots_applied), (0, 0));
        first.step(frame(&a, &ac)).unwrap();
        assert_eq!((first.shots_applied, second.shots_applied), (1, 0));
        assert_eq!(pose(&second), second_pose);
        assert_eq!(second.agent.character().unwrap().rng, second_rng);
        assert_eq!(second.native_reference.last().unwrap().rot, Quat::IDENTITY.to_array());
        assert_ne!(first.agent.incoming.last().unwrap().rotation, second.rig.frames(&b).last().unwrap().rotation);
        assert_eq!(second.phase, Phase::Balancing);
        let first_pose = pose(&first);
        let first_incoming: Vec<_> = first.agent.incoming.iter().map(|f| f.rotation).collect();
        let mut f = frame(&b, &bc);
        f.hit = Some(HitInput {point:b[0].pos, delta_velocity:3.5, ..hit});
        assert_eq!(second.step(f).unwrap().phase, Phase::Falling);
        assert_eq!((first.shots_applied, second.shots_applied), (1, 1));
        assert_eq!(pose(&first), first_pose);
        assert_eq!(first.agent.incoming.iter().map(|f| f.rotation).collect::<Vec<_>>(), first_incoming);
        assert_eq!(first.phase, Phase::Reacting);
        let second_pose = pose(&second);
        let mut f = frame(&a, &ac);
        f.dead = true;
        cleared(&first.step(f).unwrap());
        assert_eq!(first.phase, Phase::Dead);
        assert!(!second.dead && second.started);
        assert_eq!(pose(&second), second_pose);
        assert_eq!(first.step(frame(&a, &ac)).unwrap().phase, Phase::Dead);
        drop(first);
        let mut first = Controller::new(&a).unwrap();
        assert!(!first.dead && !first.started && !first.failed);
        assert!(first.pending_hit.is_none());
        assert_eq!(first.shots_applied, 0);
        assert_eq!(first.step(frame(&a, &ac)).unwrap().phase, Phase::Balancing);
        assert_eq!(second.phase, Phase::Falling);
        assert_eq!(second.shots_applied, 1);
        assert_eq!(pose(&second), second_pose);
        finite(&second.step(frame(&b, &bc)).unwrap());
        assert_eq!(second.shots_applied, 1, "recreating its neighbor must not replay a shot");
        let mut bad = frame(&a, &ac);
        bad.dt = f32::NAN;
        assert!(first.step(bad).is_err());
        assert!(!second.failed);
        finite(&second.step(frame(&b, &bc)).unwrap());
    }
    #[test]
    fn unlocalized_zero_shove_uses_unknown_point_sentinel() {
        let mut bodies = humanoid();
        for b in &mut bodies { b.pos[0] += 10.0; }
        let hit = HitInput {point:[0.0;3],direction:[0.0;3],delta_velocity:0.0,body_part:0};
        let mut input = frame(&bodies,&[]);
        input.hit = Some(hit);
        assert!(validate_frame(&input).is_ok(),"zero point is unknown, not an impact at world origin");
        input.hit = Some(HitInput {point:[0.01,0.0,0.0],..hit});
        assert!(validate_frame(&input).is_err(),"nonzero localized points retain the distance guard");
        input.hit = Some(HitInput {body_part:100,..hit});
        assert!(validate_frame(&input).is_err());
        input.hit = Some(HitInput {direction:[f32::NAN,0.0,0.0],..hit});
        assert!(validate_frame(&input).is_err());
    }
    #[test]
    fn motor_pose_inverts_bind_facing_and_contracts_virtual_chain() {
        if std::env::var_os("NVF_MOTOR_PRIVATE_CHILD").is_none() {
            let output = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "agent_controller::tests::motor_pose_inverts_bind_facing_and_contracts_virtual_chain", "--nocapture"])
                .env("NVF_MOTOR_PRIVATE_CHILD", "1").output().unwrap();
            assert!(output.status.success(), "{}\n{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
            return;
        }
        let mut bodies = humanoid_missing(&[10, 13, 17]);
        bodies[0].name = "Bip01 NonAccum".into();
        let yaw = Quat::from_rotation_z(0.83);
        for (i, b) in bodies.iter_mut().enumerate() {
            b.pos = (yaw * Vec3::from_array(b.pos)).to_array();
            b.rot = (yaw * Quat::from_rotation_x(0.11 * i as f32)
                * Quat::from_rotation_y(-0.07 * i as f32)).to_array();
        }
        let mut ctl = Controller::new(&bodies).unwrap();
        ctl.started = true;
        ctl.phase = Phase::Reacting;
        let mut measured = bodies.clone();
        let turn = Quat::from_rotation_z(-0.31) * Quat::from_rotation_x(0.18);
        for b in &mut measured { b.rot = (turn * quat(b)).to_array(); }
        let frames = ctl.rig.frames(&measured);
        let mut character = ctl.agent.character().unwrap().clone();
        let angles: Vec<_> = (0..character.joints.len()).map(|i| character.angle(i, &frames)).collect();
        for (e, a) in character.eff.iter_mut().zip(angles) { e.desired = a; }
        for m in ctl.pose_motor_targets(&measured, &character).unwrap() {
            let i = m.body as usize;
            let expected = quat(&measured[measured[i].parent as usize]).inverse() * quat(&measured[i]);
            assert!(Quat::from_array(m.rot).dot(expected).abs() > 0.99999, "body {i}");
        }
        // A virtual spine's desired angle must reach its actual descendant neck.
        let before = ctl.pose_motor_targets(&measured, &character).unwrap();
        character.eff[9].desired[0] += 0.15;
        let after = ctl.pose_motor_targets(&measured, &character).unwrap();
        let neck = measured.iter().position(|b| b.name == "Bip01 Neck").unwrap();
        assert!(Quat::from_array(before[neck-1].rot).dot(Quat::from_array(after[neck-1].rot)).abs() < 0.9999);
        character.eff[0].desired[0] = f32::NAN;
        assert!(ctl.pose_motor_targets(&measured, &character).is_err());
    }

    #[test]
    fn authored_mapping_validation_and_support_planes() {
        let b = humanoid();
        let rig = Rig::author(&b).unwrap();
        assert_eq!(rig.nodes.len(), 21);
        let mut roundoff = b.clone();
        roundoff[1].mass = f32::from_bits(roundoff[1].mass.to_bits()+1);
        assert!(rig.check_layout(&roundoff,true).is_ok());
        roundoff[1].mass *= 1.01;
        assert!(rig.check_layout(&roundoff,true).is_err());
        assert!(rig.nodes[9].t > 0.0 && rig.nodes[9].t < 1.0);
        for missing in [&[][..], &[10, 13, 17][..], &[8, 9, 10, 11, 13, 17][..]] {
            let host = humanoid_missing(missing);
            validate_bodies(&host).unwrap();
            let r = Rig::author(&host).unwrap();
            let assigned: f32 = r.build.parts.iter().map(|p| p.mass).sum();
            assert!((assigned - host.iter().map(|b| b.mass).sum::<f32>()).abs() < 1e-4);
            assert_eq!(r.build.parts.len(), 21);
        }
        let mut proxy = humanoid_missing(&[10, 13, 17]);
        proxy[0].name = "Bip01 NonAccum".into();
        assert_eq!(Rig::author(&proxy).unwrap().build.parts.len(), 21);
        proxy[1].name = "Bip01 NonAccum".into();
        assert!(Rig::author(&proxy).is_err());
        let mut invalid = b.clone();
        invalid[1].name = "Unknown body".into();
        assert!(Rig::author(&invalid).is_err());
        let mut invalid = b.clone();
        invalid[1].parent = 1;
        assert!(validate_bodies(&invalid).is_err());
        let mut invalid = b.clone();
        invalid[1].rot = [0.; 4];
        assert!(validate_bodies(&invalid).is_err());
        let mut invalid = b.clone();
        invalid[1].lin_vel[0] = f32::INFINITY;
        assert!(validate_bodies(&invalid).is_err());
        let contacts = support(&b);
        let w = contact_world(&contacts);
        let p = Vec3::from_array(contacts[0].point);
        assert!(w.ground(p + Vec3::Z * 0.2, 0.5).is_some());
        assert!(contact_world(&[]).ground(p + Vec3::Z * 0.2, 0.5).is_none());
        let mut bad = contacts.clone();
        bad[0].normal = [0.; 3];
        assert!(validate_frame(&frame(&b, &bad)).is_err());
        let mut bad = contacts.clone();
        bad[0].body = 100;
        assert!(validate_frame(&frame(&b, &bad)).is_err());
        let bad = vec![contacts[0]; 65];
        assert!(validate_frame(&frame(&b, &bad)).is_err());
        let normal = Vec3::new(0.2, 0., 1.).normalize();
        let slope = [ContactInput {
            body: 0,
            point: [0.; 3],
            normal: normal.to_array(),
            impulse: 0.,
        }];
        let world = contact_world(&slope);
        let hit = world.contact(Vec3::Z * 0.2, -Vec3::Z, 0.5).unwrap();
        assert!(hit.1.dot(normal) > 0.99);
    }
}
