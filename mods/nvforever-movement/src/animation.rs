// SPDX-License-Identifier: GPL-3.0-only
//! Original procedural traversal, not sampled game/foreign clips. Arrays are xyzw quaternions.
//! Bind once per skeleton; sample against *this frame's* native local pose, not last output.
//! Authored body coordinates are +X right, +Y forward, +Z up; anatomy calibrates rig axes.
//! Segment axes come from bind transforms, never assumed bone-local Euler axes.
//! This poses the third rig used by --first-person-body;
//! the stock motion API does not expose the separate first-person weapon/arms rig.

pub type Quat = [f32; 4];
const ID: Quat = [0., 0., 0., 1.];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BonePose {
    pub rot: Quat,
    pub pos: [f32; 3],
}
impl Default for BonePose {
    fn default() -> Self {
        Self {
            rot: ID,
            pos: [0.; 3],
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Inactive,
    Vault,
    LedgeGrab,
    Climb,
    Slide,
}

#[derive(Clone, Copy, Debug)]
pub struct Frame {
    pub mode: Mode,
    /// Normalized move progress, clamped to 0..1. LedgeGrab is an approach/settle, not a loop.
    pub progress: f32,
    pub dt: f32,
    /// Ledge height above feet in game units; only biases reach, never moves the actor.
    pub ledge_height: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Role {
    Pelvis,
    Spine,
    Chest,
    UpperArm,
    Forearm,
    Hand,
    Thigh,
    Calf,
    Foot,
}
#[derive(Clone, Copy, Debug)]
struct Joint {
    index: usize,
    role: Role,
    side: f32,
    axis: Option<[f32; 3]>,
}

/// Bone indices use SkeletonInfo's names/rest ordering (the host's pose index contract).
#[derive(Clone, Debug)]
pub struct Animator {
    parents: Vec<i32>,
    rest: Vec<Quat>,
    global: Vec<Quat>,
    basis: [[f32; 3]; 3],
    joints: Vec<Joint>,
    offsets: Vec<Quat>,
    weight: f32,
}
impl Animator {
    /// Reject malformed metadata/topology rather than guessing a skeleton or an axis.
    pub fn bind(
        names: &[String],
        parents: &[i32],
        rest: &[BonePose],
    ) -> Result<Self, &'static str> {
        let n = names.len();
        if n == 0 || n > 4096 || parents.len() != n || rest.len() != n {
            return Err("skeleton dimensions");
        }
        if rest.iter().any(|p| !valid_pose(p)) {
            return Err("invalid bind transform");
        }
        if parents.iter().any(|&p| p < -1 || p >= n as i32) {
            return Err("invalid parent");
        }
        let local: Vec<_> = rest.iter().map(|p| normalize(p.rot)).collect();
        let mut global = vec![ID; n];
        let mut positions = vec![[0.; 3]; n];
        for i in 0..n {
            let mut chain = Vec::new();
            let mut p = i as i32;
            while p >= 0 {
                if chain.len() >= n {
                    return Err("cyclic skeleton");
                }
                chain.push(p as usize);
                p = parents[p as usize];
            }
            let mut q = ID;
            for j in chain.into_iter().rev() {
                let offset = rotate(q, rest[j].pos);
                for k in 0..3 {
                    positions[i][k] += offset[k];
                }
                q = mul(q, local[j]);
            }
            global[i] = q;
        }
        let mut joints = Vec::new();
        for (index, name) in names.iter().enumerate() {
            let (role, side, child) = match name.as_str() {
                "Bip01 Pelvis" => (Role::Pelvis, 0., None),
                // Some native rigs use NonAccum as the hip: require anatomical children.
                "Bip01 NonAccum"
                    if !names.iter().any(|n| n == "Bip01 Pelvis")
                        && ["Bip01 Spine", "Bip01 L Thigh", "Bip01 R Thigh"]
                            .iter()
                            .all(|child| {
                                names
                                    .iter()
                                    .position(|n| n == child)
                                    .is_some_and(|c| parents[c] == index as i32)
                            }) =>
                {
                    (Role::Pelvis, 0., None)
                }
                "Bip01 Spine" => (Role::Spine, 0., None),
                "Bip01 Spine1" => (Role::Chest, 0., None),
                "Bip01 L UpperArm" => (Role::UpperArm, -1., Some("Bip01 L Forearm")),
                "Bip01 R UpperArm" => (Role::UpperArm, 1., Some("Bip01 R Forearm")),
                "Bip01 L Forearm" => (Role::Forearm, -1., Some("Bip01 L Hand")),
                "Bip01 R Forearm" => (Role::Forearm, 1., Some("Bip01 R Hand")),
                "Bip01 L Hand" => (Role::Hand, -1., None),
                "Bip01 R Hand" => (Role::Hand, 1., None),
                "Bip01 L Thigh" => (Role::Thigh, -1., Some("Bip01 L Calf")),
                "Bip01 R Thigh" => (Role::Thigh, 1., Some("Bip01 R Calf")),
                "Bip01 L Calf" => (Role::Calf, -1., Some("Bip01 L Foot")),
                "Bip01 R Calf" => (Role::Calf, 1., Some("Bip01 R Foot")),
                "Bip01 L Foot" => (Role::Foot, -1., None),
                "Bip01 R Foot" => (Role::Foot, 1., None),
                _ => continue,
            };
            // Locate the direct child: bind child translations are in this bone's frame.
            let axis = match child {
                Some(child) => {
                    let Some(c) = names.iter().position(|n| n == child) else {
                        continue;
                    };
                    if parents[c] != index as i32 {
                        continue;
                    }
                    let Some(v) = unit(rest[c].pos) else { continue };
                    Some(rotate(global[index], v))
                }
                None => None,
            };
            joints.push(Joint {
                index,
                role,
                side,
                axis,
            });
        }
        let fallback = global[parents.iter().position(|&p| p < 0).unwrap()];
        let basis = body_basis(
            names,
            &positions,
            joints
                .iter()
                .find(|j| j.role == Role::Pelvis)
                .map(|j| j.index),
            fallback,
        );
        Ok(Self {
            parents: parents.to_vec(),
            rest: local,
            global,
            basis,
            joints,
            offsets: vec![ID; n],
            weight: 0.,
        })
    }

    pub fn weight(&self) -> f32 {
        self.weight
    }
    pub fn bound_indices(&self) -> Vec<u32> {
        self.joints.iter().map(|j| j.index as u32).collect()
    }
    /// Hard lifecycle/safety release: call when suspended, disabled, actor/skeleton changes.
    pub fn reset(&mut self) {
        self.weight = 0.;
        self.offsets.fill(ID);
    }

    /// Sparse absolute local poses for PoseOut.bones; no root/head/camera/weapon nodes.
    /// Inactive blends to current vanilla over 180 ms then emits nothing. No positions
    /// are changed, preserving limb lengths, root displacement and the native camera node.
    pub fn sample(&mut self, frame: Frame, vanilla: &[BonePose]) -> Vec<(u32, BonePose)> {
        if vanilla.len() != self.rest.len()
            || vanilla.iter().any(|p| !valid_pose(p))
            || !frame.dt.is_finite()
            || frame.dt < 0.
            || !frame.progress.is_finite()
            || !frame.ledge_height.is_finite()
        {
            self.reset();
            return Vec::new();
        }
        let active = frame.mode != Mode::Inactive;
        let dt = frame.dt.min(0.1);
        self.weight = if active {
            (self.weight + dt / 0.12).min(1.)
        } else {
            (self.weight - dt / 0.18).max(0.)
        };
        if self.weight <= 0. {
            self.offsets.fill(ID);
            return Vec::new();
        }
        if active {
            let p = frame.progress.clamp(0., 1.);
            let mut target_global = self.global.clone();
            for j in &self.joints {
                let (direction, pitch, roll) =
                    curve(frame.mode, p, j.role, j.side, frame.ledge_height);
                target_global[j.index] = if let (Some(axis), Some(direction)) = (j.axis, direction)
                {
                    let direction = std::array::from_fn(|k| {
                        (0..3).map(|i| self.basis[i][k] * direction[i]).sum()
                    });
                    mul(between(axis, direction, self.basis), self.global[j.index])
                } else {
                    mul(
                        mul(about(self.basis[0], pitch), about(self.basis[1], roll)),
                        self.global[j.index],
                    )
                };
            }
            // Root/unknown nodes can carry a different part of the native root rotation
            // than the bind pose. Resolve against current locals, not bind locals.
            let native_local: Vec<_> = vanilla.iter().map(|p| normalize(p.rot)).collect();
            let known: Vec<_> = self.joints.iter().map(|j| j.index).collect();
            let mut resolved = vec![None; self.rest.len()];
            for i in 0..self.rest.len() {
                resolve(
                    i,
                    &self.parents,
                    &native_local,
                    &target_global,
                    &known,
                    &mut resolved,
                );
            }
            let follow = 1. - (-dt / 0.045).exp();
            for j in &self.joints {
                let i = j.index;
                let parent = self.parents[i];
                let pg = if parent < 0 {
                    ID
                } else {
                    resolved[parent as usize].unwrap()
                };
                let local = mul(conjugate(pg), target_global[i]);
                let delta = mul(local, conjugate(normalize(vanilla[i].rot)));
                self.offsets[i] = blend(self.offsets[i], delta, follow);
            }
        }
        self.joints
            .iter()
            .map(|j| {
                let p = vanilla[j.index];
                (
                    j.index as u32,
                    BonePose {
                        rot: normalize(mul(
                            blend(ID, self.offsets[j.index], smooth(self.weight)),
                            normalize(p.rot),
                        )),
                        pos: p.pos,
                    },
                )
            })
            .collect()
    }
}

fn body_basis(
    names: &[String],
    positions: &[[f32; 3]],
    pelvis: Option<usize>,
    fallback: Quat,
) -> [[f32; 3]; 3] {
    let position = |name: &str| names.iter().position(|n| n == name).map(|i| positions[i]);
    let delta = |a: [f32; 3], b: [f32; 3]| std::array::from_fn(|i| a[i] - b[i]);
    let up = pelvis.and_then(|hip| {
        ["Bip01 Head", "Bip01 Spine1", "Bip01 Spine"]
            .iter()
            .find_map(|name| unit(delta(position(name)?, positions[hip])))
    });
    if let Some(up) = up {
        for (left, right) in [
            ("Bip01 L Thigh", "Bip01 R Thigh"),
            ("Bip01 L UpperArm", "Bip01 R UpperArm"),
        ] {
            let Some(offset) = position(right)
                .zip(position(left))
                .map(|(r, l)| delta(r, l))
            else {
                continue;
            };
            // Remove unequal hip/shoulder height before constructing a right-handed frame.
            let vertical: f32 = offset.iter().zip(up).map(|(a, b)| a * b).sum();
            if let Some(right) = unit(std::array::from_fn(|i| offset[i] - up[i] * vertical)) {
                if let Some(ahead) = unit(cross(up, right)) {
                    return [cross(ahead, up), ahead, up];
                }
            }
        }
    }
    // shortcut: incomplete/degenerate anatomy uses root axes; calibrate fully with real anatomy.
    [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]].map(|v| rotate(fallback, v))
}

fn resolve(
    i: usize,
    parents: &[i32],
    rest: &[Quat],
    targets: &[Quat],
    known: &[usize],
    out: &mut [Option<Quat>],
) -> Quat {
    if let Some(q) = out[i] {
        return q;
    }
    let q = if known.contains(&i) {
        targets[i]
    } else {
        let p = parents[i];
        mul(
            if p < 0 {
                ID
            } else {
                resolve(p as usize, parents, rest, targets, known, out)
            },
            rest[i],
        )
    };
    out[i] = Some(q);
    q
}

/// Authored anatomical segment directions in body space. Reach -> catch -> pull ->
/// knee plant -> push -> recover; slide compresses, extends one leg, then plants it.
fn curve(mode: Mode, p: f32, role: Role, side: f32, height: f32) -> (Option<[f32; 3]>, f32, f32) {
    let (reach, pull, tuck, recover, slide) = match mode {
        Mode::Vault => (
            1. - ramp(p, 0.15, 0.55),
            pulse(p, 0.1, 0.45, 0.8),
            pulse(p, 0.1, 0.5, 0.95),
            ramp(p, 0.72, 1.),
            false,
        ),
        Mode::LedgeGrab => (
            1.,
            ramp(p, 0., 1.) * 0.25,
            ramp(p, 0.2, 1.) * 0.3,
            0.,
            false,
        ),
        Mode::Climb => (
            1. - ramp(p, 0., 0.65),
            pulse(p, 0., 0.4, 0.85),
            pulse(p, 0.05, 0.5, 0.9),
            ramp(p, 0.7, 1.),
            false,
        ),
        Mode::Slide => (0., 0., pulse(p, 0., 0.22, 1.), ramp(p, 0.7, 1.), true),
        Mode::Inactive => (0., 0., 0., 1., false),
    };
    let keep = 1. - recover;
    let left = side < 0.;
    let dir = match role {
        Role::UpperArm if slide => Some([side * 0.35, 0.25 + 0.25 * tuck, -0.8]),
        Role::Forearm if slide => Some([side * 0.15, 0.65, 0.15 + 0.25 * tuck]),
        Role::Thigh if slide => Some([
            side * 0.1,
            0.8,
            if left {
                -0.2 - 0.55 * recover
            } else {
                -0.65 + 0.55 * tuck
            },
        ]),
        Role::Calf if slide => Some([
            side * 0.05,
            if left {
                (0.35 + 0.4 * tuck) * keep
            } else {
                -0.85 * tuck
            },
            -0.45,
        ]),
        Role::UpperArm => Some([
            side * (0.2 + 0.12 * pull),
            0.85 - 0.3 * pull,
            ((height - 105.) / 70.).clamp(-0.85, 0.7) * reach - 0.25 * pull - 0.8 * recover,
        ]),
        Role::Forearm => Some([
            side * -0.08,
            0.8 + 0.15 * pull,
            ((height - 100.) / 70.).clamp(-0.8, 0.75) * reach + 0.1 * pull - 0.4 * recover,
        ]),
        Role::Thigh => Some([
            side * 0.12,
            tuck * if left { 1.0 } else { 0.55 },
            -0.9 + tuck * if left { 1.15 } else { 0.7 },
        ]),
        Role::Calf => Some([side * 0.04, -0.8 * tuck, -1. + 0.6 * tuck]),
        _ => None,
    };
    let pitch = match role {
        Role::Pelvis => {
            if slide {
                -0.35 * tuck
            } else {
                -0.12 * tuck
            }
        }
        Role::Spine => {
            if slide {
                0.45 * tuck
            } else {
                -0.23 * pull * keep
            }
        }
        Role::Chest => {
            if slide {
                0.15 * tuck
            } else {
                -0.18 * reach * keep
            }
        }
        Role::Hand => {
            if slide {
                -0.18 * tuck
            } else {
                -0.4 * reach * keep + 0.25 * pull
            }
        }
        Role::Foot => -0.25 * tuck * keep,
        _ => 0.,
    };
    (
        dir,
        pitch,
        if role == Role::Pelvis {
            0.08 * tuck * keep
        } else {
            0.
        },
    )
}
fn smooth(p: f32) -> f32 {
    p * p * (3. - 2. * p)
}
fn ramp(p: f32, a: f32, b: f32) -> f32 {
    smooth(((p - a) / (b - a)).clamp(0., 1.))
}
fn pulse(p: f32, a: f32, b: f32, c: f32) -> f32 {
    if p < b {
        ramp(p, a, b)
    } else {
        1. - ramp(p, b, c)
    }
}
fn valid_pose(p: &BonePose) -> bool {
    p.pos.iter().chain(p.rot.iter()).all(|x| x.is_finite())
        && p.rot.iter().map(|x| x * x).sum::<f32>().is_finite()
        && p.rot.iter().map(|x| x * x).sum::<f32>() > 1e-12
}
fn conjugate(q: Quat) -> Quat {
    [-q[0], -q[1], -q[2], q[3]]
}
fn normalize(q: Quat) -> Quat {
    let l = q.iter().map(|x| x * x).sum::<f32>().sqrt();
    if l > 1e-8 {
        q.map(|x| x / l)
    } else {
        ID
    }
}
fn mul(a: Quat, b: Quat) -> Quat {
    [
        a[3] * b[0] + a[0] * b[3] + a[1] * b[2] - a[2] * b[1],
        a[3] * b[1] - a[0] * b[2] + a[1] * b[3] + a[2] * b[0],
        a[3] * b[2] + a[0] * b[1] - a[1] * b[0] + a[2] * b[3],
        a[3] * b[3] - a[0] * b[0] - a[1] * b[1] - a[2] * b[2],
    ]
}
fn blend(a: Quat, mut b: Quat, t: f32) -> Quat {
    if a.iter().zip(b).map(|(a, b)| a * b).sum::<f32>() < 0. {
        b = b.map(|x| -x);
    }
    normalize(std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t))
}
fn unit(v: [f32; 3]) -> Option<[f32; 3]> {
    let l = v.iter().map(|x| x * x).sum::<f32>().sqrt();
    (l.is_finite() && l > 1e-6).then(|| v.map(|x| x / l))
}
fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
fn about(axis: [f32; 3], angle: f32) -> Quat {
    let (s, c) = (angle * 0.5).sin_cos();
    [axis[0] * s, axis[1] * s, axis[2] * s, c]
}
fn rotate(q: Quat, v: [f32; 3]) -> [f32; 3] {
    let r = mul(mul(q, [v[0], v[1], v[2], 0.]), conjugate(q));
    [r[0], r[1], r[2]]
}
fn between(a: [f32; 3], b: [f32; 3], basis: [[f32; 3]; 3]) -> Quat {
    let Some(b) = unit(b) else { return ID };
    let d = a
        .iter()
        .zip(b)
        .map(|(a, b)| a * b)
        .sum::<f32>()
        .clamp(-1., 1.);
    if d < -0.9999 {
        let axis = unit(cross(a, basis[0]))
            .or_else(|| unit(cross(a, basis[1])))
            .unwrap();
        about(axis, std::f32::consts::PI)
    } else {
        let c = cross(a, b);
        normalize([c[0], c[1], c[2], 1. + d])
    }
}
