// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 cyberquach.
// Betterer Walk and Run is free software: you can redistribute it and/or modify
// it under the GNU General Public License as published by the Free Software
// Foundation, either version 3, or (at your option) any later version.
// Distributed WITHOUT ANY WARRANTY; without even the implied warranty of
// MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE. See LICENSE and
// <https://www.gnu.org/licenses/>. Keep this notice and attribution to cyberquach.
// Modified 2026-12-20: Rust measured-contact reference conditioner for NVForever.
//! Adapted from cyberquach/betterer-walk-and-run src/core/ground.cc
//! (FootGround::apply: lower support + 30% toward higher, down faster than up).
//! retarget.cc informs coherent whole-body placement, not a port of its IK.
//! Upstream main reported revision (preserved verbatim):
//! 741ac8603e7f3770f788baece5b8772abb3b465f904c7b5ad36e8a69cc1df317
//! Sources: https://github.com/cyberquach/betterer-walk-and-run/tree/main/src/core
//!
//! Integration: declare this module beside agent_controller; keep one state per
//! actor and call apply on a FRESH world-space reference each frame, in host body
//! order, with explicit host foot indices. Transforms use the SAME COM frame as
//! BodyInput, SI metres, Z-up. Never modify measured feedback passed to sync.
//! Reset state on teleport, rig/ownership changes, death or suspension.
//! No contacts (including kinematic/capsule-grounded bodies) means unchanged
//! reference and cleared state; grounded alone cannot supply a support height.
//! No rays, inferred terrain, ARDY, forces, or engine/root ownership changes.

use crate::{agent_controller::ContactInput, controller::BodyInput};
use delirium::prelude::{Quat, Transform, Vec3};

#[derive(Default)]
pub struct GroundReference {
    lift: f32,
}

impl GroundReference {
    pub fn reset(&mut self) {
        self.lift = 0.0;
    }

    /// Returns applied vertical hip/body shift in metres. Invalid input is
    /// transactional: neither state nor reference changes on Err.
    /// shortcut: rigid reference shift, not foot IK; add calibrated leg geometry
    /// and two-bone solves before claiming planted feet or reach preservation.
    pub fn apply(
        &mut self,
        bodies: &[BodyInput],
        contacts: &[ContactInput],
        reference: &mut [Transform],
        feet: [usize; 2],
        dt: f32,
    ) -> Result<f32, &'static str> {
        if bodies.is_empty()
            || bodies.len() != reference.len()
            || feet[0] == feet[1]
            || feet.iter().any(|&i| i >= bodies.len())
            || !dt.is_finite()
            || !(1.0 / 240.0..=1.0 / 20.0).contains(&dt)
            || contacts.len() > 64
        {
            return Err("invalid reference layout, feet, dt or contact count");
        }
        let position_ok = |p: Vec3| p.is_finite() && p.abs().max_element() <= 1e6;
        let rotation_ok = |q: Quat| q.is_finite() && (q.length_squared() - 1.0).abs() <= 0.01;
        for (b, r) in bodies.iter().zip(reference.iter()) {
            if !position_ok(Vec3::from_array(b.pos))
                || !rotation_ok(Quat::from_array(b.rot))
                || !position_ok(r.translation)
                || !rotation_ok(r.rotation)
            {
                return Err("invalid world reference or measured pose");
            }
        }
        let mut sum = [0.0; 2];
        let mut count = [0u32; 2];
        for c in contacts {
            let i = c.body as usize;
            let p = Vec3::from_array(c.point);
            let n = Vec3::from_array(c.normal);
            if i >= bodies.len()
                || !position_ok(p)
                || !n.is_finite()
                || !(0.5..=1.5).contains(&n.length_squared())
                || !c.impulse.is_finite()
                || !(0.0..=1e5).contains(&c.impulse)
            {
                return Err("invalid measured contact");
            }
            let offset = p - Vec3::from_array(bodies[i].pos);
            if offset.length() > 3.0 {
                return Err("contact too far from measured body");
            }
            if n.normalize().z <= 0.45 {
                continue;
            }
            if let Some(side) = feet.iter().position(|&foot| foot == i) {
                // Carry the measured contact's body-local offset into the native
                // reference; never assume an ankle COM is a sole or invent a ray.
                let local = Quat::from_array(bodies[i].rot).normalize().inverse() * offset;
                let target = reference[i].translation + reference[i].rotation.normalize() * local;
                sum[side] += (p.z - target.z).clamp(-0.15, 0.15);
                count[side] += 1;
            }
        }
        let mut held = [0.0; 2];
        for side in 0..2 {
            if count[side] != 0 {
                held[side] = sum[side] / count[side] as f32;
            }
        }
        let aim = match (count[0] != 0, count[1] != 0) {
            (false, false) => {
                self.reset();
                return Ok(0.0);
            }
            (true, false) => held[0],
            (false, true) => held[1],
            (true, true) => held[0].min(held[1]) + 0.3 * (held[0] - held[1]).abs(),
        };
        // Exponential, non-overshooting alternative to upstream's springTo.
        let tau = if aim < self.lift { 0.12 } else { 0.7 };
        self.lift += (aim - self.lift) * (1.0 - (-dt / tau).exp());
        self.lift = self.lift.clamp(-0.15, 0.15);
        // World frames must move together: pelvis-only placement tears siblings.
        for frame in reference {
            frame.translation.z += self.lift;
        }
        Ok(self.lift)
    }
}
