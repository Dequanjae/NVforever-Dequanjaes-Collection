// SPDX-License-Identifier: GPL-3.0-only
//! Authored, bounded single-foot corrective drive; no animation/model assets.
//! shortcut: support contacts approximate a local plane; add host target-foot
//! ground probes before enabling this planner near edges, stairs or moving supports.
use super::{BodyForce, ContactInput, bounded, length, scale, sub};
use crate::controller::BodyInput;

pub struct Planner {
    feet: Option<[usize; 2]>,
    swing: Option<Swing>,
    last: usize,
}
struct Swing {
    side: usize,
    start: [f32; 3],
    goal: [f32; 3],
    elapsed: f32,
}
impl Planner {
    pub fn new(bodies: &[BodyInput]) -> Self {
        let find = |side: &str| {
            bodies.iter().position(|b| {
                let name = b.name.to_ascii_lowercase().replace('_', " ");
                name.contains(side) && name.contains("foot")
            })
        };
        Self {
            feet: find("l ").zip(find("r ")).map(|(l, r)| [l, r]),
            swing: None,
            last: 1,
        }
    }
    pub fn reset(&mut self) {
        self.swing = None;
    }
    pub fn drive(
        &mut self,
        bodies: &[BodyInput],
        contacts: &[ContactInput],
        dt: f32,
        enabled: bool,
    ) -> Option<BodyForce> {
        if !enabled {
            self.reset();
            return None;
        }
        let feet = self.feet?;
        let support = feet.map(|i| {
            contacts
                .iter()
                .find(|c| usize::from(c.body) == i && c.normal[2] > 0.7)
        });
        if support.iter().all(Option::is_none) {
            self.reset();
            return None;
        }
        if self.swing.is_none() {
            // Accumulate in f64 so finite per-body masses cannot overflow the sum.
            let mass: f64 = bodies.iter().map(|b| f64::from(b.mass)).sum();
            let mut capture = [0.; 3];
            for body in bodies {
                let weight = (f64::from(body.mass) / mass) as f32;
                for (axis, value) in capture.iter_mut().enumerate().take(2) {
                    *value += weight * (body.pos[axis] + body.lin_vel[axis] * 0.25);
                }
            }
            let centre = [
                (bodies[feet[0]].pos[0] + bodies[feet[1]].pos[0]) * 0.5,
                (bodies[feet[0]].pos[1] + bodies[feet[1]].pos[1]) * 0.5,
                0.,
            ];
            let error = sub(capture, centre);
            if length(error) < 0.12 {
                return None;
            }
            let candidate = 1 - self.last;
            let side = if support[1 - candidate].is_some() {
                candidate
            } else {
                1 - candidate
            };
            let ground = support[1 - side]?;
            let foot = &bodies[feet[side]];
            let delta = bounded(error, 0.30);
            let clearance = (foot.pos[2] - ground.point[2]).clamp(0.03, 0.20);
            self.swing = Some(Swing {
                side,
                start: foot.pos,
                goal: [
                    foot.pos[0] + delta[0],
                    foot.pos[1] + delta[1],
                    ground.point[2] + clearance,
                ],
                elapsed: 0.,
            });
        }
        let swing = self.swing.as_mut()?;
        if support[1 - swing.side].is_none() {
            self.reset();
            return None;
        }
        swing.elapsed = (swing.elapsed + dt).min(0.30);
        let t = swing.elapsed / 0.30;
        let eased = t * t * (3. - 2. * t);
        let mut target = [0.; 3];
        for (i, value) in target.iter_mut().enumerate() {
            *value = swing.start[i] + (swing.goal[i] - swing.start[i]) * eased;
        }
        target[2] += 0.07 * (std::f32::consts::PI * t).sin();
        let index = feet[swing.side];
        let foot = &bodies[index];
        let acceleration = sub(scale(sub(target, foot.pos), 50.), scale(foot.lin_vel, 8.));
        let force = bounded(scale(acceleration, foot.mass), 250.);
        if !force.iter().all(|x| x.is_finite()) {
            self.reset();
            return None;
        }
        let out = BodyForce {
            body: index as u16,
            force,
            torque: [0.; 3],
        };
        if t >= 1. {
            self.last = swing.side;
            self.swing = None;
        }
        Some(out)
    }
}
