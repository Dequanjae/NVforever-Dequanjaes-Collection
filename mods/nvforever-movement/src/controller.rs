// SPDX-License-Identifier: GPL-3.0-only
//! Independently authored game-unit controller; no foreign hooks or assets.
use crate::settings::Settings;
use std::ops::{Add, Mul, Sub};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct V(pub f32, pub f32, pub f32);
impl Add for V {
    type Output = Self;
    fn add(self, b: Self) -> Self {
        V(self.0 + b.0, self.1 + b.1, self.2 + b.2)
    }
}
impl Sub for V {
    type Output = Self;
    fn sub(self, b: Self) -> Self {
        V(self.0 - b.0, self.1 - b.1, self.2 - b.2)
    }
}
impl Mul<f32> for V {
    type Output = Self;
    fn mul(self, k: f32) -> Self {
        V(self.0 * k, self.1 * k, self.2 * k)
    }
}
impl V {
    pub fn dot(self, b: Self) -> f32 {
        self.0 * b.0 + self.1 * b.1 + self.2 * b.2
    }
    pub fn len(self) -> f32 {
        self.dot(self).sqrt()
    }
    pub fn flat(self) -> Self {
        V(self.0, self.1, 0.)
    }
    pub fn unit(self) -> Self {
        let l = self.len();
        if l > 0.0001 {
            self * (1. / l)
        } else {
            Self::default()
        }
    }
    pub fn finite(self) -> bool {
        [self.0, self.1, self.2].iter().all(|v| v.is_finite())
    }
    pub fn cap(self, max: f32) -> Self {
        if self.len() > max {
            self.unit() * max
        } else {
            self
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum Mode {
    #[default]
    Ground,
    Air,
    Crouch,
    Slide,
    Vault,
    LedgeGrab,
    Climb,
    Suspended,
}
impl Mode {
    pub fn name(self) -> &'static str {
        match self {
            Self::Ground => "ground",
            Self::Air => "air",
            Self::Crouch => "crouch",
            Self::Slide => "slide",
            Self::Vault => "vault",
            Self::LedgeGrab => "ledge-grab",
            Self::Climb => "climb",
            Self::Suspended => "suspended",
        }
    }
}
#[derive(Clone, Copy, Debug, Default)]
pub struct Input {
    pub pos: V,
    pub velocity: V,
    pub wish: V,
    pub yaw: f32,
    pub grounded: bool,
    pub crouch: bool,
    pub jump: bool,
    pub suspended: bool,
}
#[derive(Clone, Copy, Debug)]
pub struct Ledge {
    pub target: V,
    pub height: f32,
}
/// Only the host supplies collision. Errors must not be interpreted as empty space.
pub trait World {
    fn clear(&mut self, from: V, to: V) -> Result<bool, String>;
    fn ledge(&mut self, origin: V, forward: V) -> Result<Option<Ledge>, String>;
    fn supported(&mut self, at: V) -> Result<bool, String>;
}
#[derive(Clone, Copy, Debug, Default)]
pub struct Output {
    pub displacement: V,
    pub air_impulse: V,
    pub pass: bool,
    pub view_drop: f32,
    pub view_roll: f32,
    pub native: bool,
    pub event: &'static str,
}
#[derive(Clone, Debug, Default)]
pub struct Controller {
    pub mode: Mode,
    pub timer: f32,
    pub cooldown: f32,
    pub velocity: V,
    pub last_pos: V,
    pub target: V,
    pub apex: f32,
    pub stage: u8,
    pub was_crouched: bool,
    pub was_jump: bool,
    pub initialized: bool,
}

/// Native desired direction plus unsnapped stick strength; never replace player look/remaps.
pub fn analog_wish(desired: V, analog: Option<(f32, f32)>) -> V {
    match analog {
        Some((push, speed)) if push.is_finite() && speed.is_finite() && speed >= 0. => {
            desired.flat().unit() * (push.clamp(0., 1.) * speed)
        }
        Some(_) => V(f32::NAN, 0., 0.), // Invalid host input reaches the normal native-handoff guard.
        None => desired,
    }
}

/// Quake projection-limited acceleration; the controller separately bounds total momentum.
pub fn accelerate(v: V, wish: V, accel: f32, dt: f32, projection_cap: f32) -> V {
    let speed = wish.len();
    if speed < 0.001 {
        return v;
    }
    let dir = wish * (1. / speed);
    let add = (speed.min(projection_cap) - v.dot(dir)).max(0.);
    v + dir * (accel * speed * dt).min(add)
}
pub fn friction(v: V, dt: f32, coefficient: f32, stop: f32) -> V {
    let speed = v.len();
    if speed < 0.001 {
        return V::default();
    }
    v * ((speed - speed.max(stop) * coefficient * dt).max(0.) / speed)
}
impl Controller {
    pub fn step(&mut self, dt: f32, i: Input, w: &mut impl World) -> Output {
        self.step_tuned(dt, i, w, Settings::default())
    }

    pub fn step_tuned(
        &mut self,
        dt: f32,
        i: Input,
        w: &mut impl World,
        settings: Settings,
    ) -> Output {
        let settings = settings.sanitized();
        let mut out = Output::default();
        if !dt.is_finite()
            || dt <= 0.
            || dt > 0.25
            || !i.pos.finite()
            || !i.velocity.finite()
            || !i.wish.finite()
            || !i.yaw.is_finite()
            || i.suspended
        {
            self.mode = Mode::Suspended;
            self.timer = 0.;
            self.velocity = V::default();
            self.initialized = false;
            return Output {
                native: true,
                event: "handoff",
                ..out
            };
        }
        // Discard a stale route after teleport/travel or an unplayed interval.
        if self.initialized && (i.pos - self.last_pos).len() > 96. {
            *self = Self::default();
            out.event = "reset-teleport";
        }
        self.initialized = true;
        self.last_pos = i.pos;
        self.cooldown = (self.cooldown - dt).max(0.);
        self.timer = (self.timer + dt).min(4.);
        let jump_edge = i.jump && !self.was_jump;
        self.was_jump = i.jump;
        let crouch_edge = i.crouch && !self.was_crouched;
        self.was_crouched = i.crouch;
        let base = if i.grounded {
            if i.crouch {
                Mode::Crouch
            } else {
                Mode::Ground
            }
        } else {
            Mode::Air
        };
        let forward = V(i.yaw.sin(), i.yaw.cos(), 0.);
        if self.mode == Mode::LedgeGrab {
            if i.crouch || self.timer > 3. || !w.supported(self.target).unwrap_or(false) {
                self.mode = base;
                self.timer = 0.;
                out.event = "ledge-drop";
                return out;
            }
            let approach = (self.velocity - i.pos).cap(320. * dt.min(0.05));
            if jump_edge && (self.velocity - i.pos).len() < 4. {
                self.mode = Mode::Climb;
                self.timer = 0.;
                self.stage = 0;
                self.apex = self.target.2.max(i.pos.2) + 4.;
                out.event = "climb-start";
            } else {
                if w.clear(i.pos, i.pos + approach).unwrap_or(false) {
                    out.pass = true;
                    out.displacement = approach;
                    return out;
                }
                self.mode = base;
                out.event = "ledge-obstructed";
                return out;
            }
        }
        if matches!(self.mode, Mode::Vault | Mode::Climb) {
            if self.timer > 2. || i.crouch || !w.supported(self.target).unwrap_or(false) {
                self.mode = base;
                out.event = "traversal-abort";
                return out;
            }
            let goal = match self.stage {
                0 => V(i.pos.0, i.pos.1, self.apex),
                1 => V(self.target.0, self.target.1, self.apex),
                _ => self.target,
            };
            let delta = goal - i.pos;
            let next = i.pos + delta.cap(320. * dt.min(0.05));
            if !w.clear(i.pos, next).unwrap_or(false) {
                self.mode = base;
                out.event = "traversal-blocked";
                return out;
            }
            out.displacement = next - i.pos;
            out.pass = true;
            if delta.len() <= 320. * dt.min(0.05) + 0.01 {
                self.stage += 1;
                if self.stage > 2 {
                    self.mode = Mode::Ground;
                    self.velocity = V::default();
                    out.event = "traversal-land";
                }
            }
            return out;
        }
        if jump_edge && self.cooldown <= 0. && !i.crouch {
            if let Ok(Some(ledge)) = w.ledge(i.pos, forward) {
                let target = ledge.target + V(0., 0., 2.);
                if ledge.height.is_finite()
                    && ledge.height > 12.
                    && ledge.height <= 150.
                    && target.finite()
                    && (target - i.pos).len() < 240.
                {
                    self.target = target;
                    self.apex = i.pos.2.max(target.2) + 4.;
                    self.stage = 0;
                    let up = V(i.pos.0, i.pos.1, self.apex);
                    let across = V(target.0, target.1, self.apex);
                    if i.grounded && ledge.height <= 100. {
                        if w.clear(i.pos, up).unwrap_or(false)
                            && w.clear(up, across).unwrap_or(false)
                            && w.clear(across, target).unwrap_or(false)
                            && w.supported(target).unwrap_or(false)
                        {
                            self.mode = Mode::Vault;
                            self.timer = 0.;
                            self.cooldown = 0.6;
                            out.event = "vault-start";
                            // This exact first segment is a subset of the already swept upward path.
                            out.displacement = (up - i.pos).cap(320. * dt.min(0.05));
                            out.pass = true;
                            return out;
                        }
                    } else {
                        let hang = target - forward * 58. - V(0., 0., 98.);
                        if (hang - i.pos).len() < 110.
                            && w.clear(i.pos, hang).unwrap_or(false)
                            && w.supported(target).unwrap_or(false)
                        {
                            self.mode = Mode::LedgeGrab;
                            self.timer = 0.;
                            self.cooldown = 0.6;
                            self.velocity = hang;
                            out.displacement = (hang - i.pos).cap(320. * dt.min(0.05));
                            out.pass = true;
                            out.event = "ledge-grab";
                            return out;
                        }
                    }
                }
            }
            out.event = "traversal-refused";
        }
        let mut v = i.velocity.flat().cap(settings.max_speed);
        if self.mode == Mode::Slide
            && self.timer < settings.slide_duration
            && i.grounded
            && i.crouch
            && !i.jump
            && v.len() > 115.
        {
            v = friction(v, dt, settings.slide_friction, 0.);
            v = accelerate(v, i.wish.flat().cap(110.), 1.5, dt, 110.);
            out.view_drop = 12.;
            out.view_roll = 0.035;
        } else {
            self.mode = base;
            let wish = i
                .wish
                .flat()
                .cap(if i.crouch { 110. } else { settings.max_speed });
            if i.grounded {
                if i.jump {
                    out.event = "jump-native";
                }
                // Landing friction also applies on Jump: repeated jumps cannot skip it.
                v = friction(v, dt, settings.ground_friction, settings.stop_speed);
                v = accelerate(v, wish, settings.ground_acceleration, dt, wish.len());
            } else {
                v = accelerate(
                    v,
                    wish,
                    settings.air_acceleration,
                    dt,
                    settings.air_speed_limit,
                );
            }
            if crouch_edge && i.grounded && i.wish.flat().len() > 1. && v.len() > 225. && !i.jump {
                self.mode = Mode::Slide;
                self.timer = 0.;
                out.event = "slide-start";
            }
        }
        v = v.cap(settings.max_speed);
        self.velocity = v;
        if i.grounded {
            out.displacement = v * dt;
        } else {
            out.air_impulse = (v - i.velocity.flat()).cap(120.);
        }
        out
    }

    pub fn encode(&self) -> Vec<u8> {
        let mut b = vec![
            b'V',
            b'M',
            2,
            self.mode as u8,
            self.stage,
            self.was_crouched as u8,
            self.initialized as u8,
            self.was_jump as u8,
        ];
        for v in [
            self.timer,
            self.cooldown,
            self.velocity.0,
            self.velocity.1,
            self.velocity.2,
            self.last_pos.0,
            self.last_pos.1,
            self.last_pos.2,
            self.target.0,
            self.target.1,
            self.target.2,
            self.apex,
        ] {
            b.extend(v.to_le_bytes());
        }
        b
    }
    pub fn decode(b: &[u8]) -> Self {
        if b.len() != 56
            || b[..3] != [b'V', b'M', 2]
            || b[3] > 7
            || b[4] > 3
            || b[5] > 1
            || b[6] > 1
            || b[7] > 1
        {
            return Self::default();
        }
        let f: Vec<f32> = b[8..]
            .chunks_exact(4)
            .map(|x| f32::from_le_bytes(x.try_into().unwrap()))
            .collect();
        if f.iter().any(|x| !x.is_finite()) || f[0] < 0. || f[1] < 0. || f[1] > 1. {
            return Self::default();
        }
        let modes = [
            Mode::Ground,
            Mode::Air,
            Mode::Crouch,
            Mode::Slide,
            Mode::Vault,
            Mode::LedgeGrab,
            Mode::Climb,
            Mode::Suspended,
        ];
        Self {
            mode: modes[b[3] as usize],
            stage: b[4],
            was_crouched: b[5] != 0,
            was_jump: b[7] != 0,
            initialized: b[6] != 0,
            timer: f[0],
            cooldown: f[1],
            velocity: V(f[2], f[3], f[4]),
            last_pos: V(f[5], f[6], f[7]),
            target: V(f[8], f[9], f[10]),
            apex: f[11],
        }
    }
}
