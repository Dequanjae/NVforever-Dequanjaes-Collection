// SPDX-License-Identifier: GPL-3.0-only
//! Target-independent native-Settings values; sanitization is also applied at every step.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    pub ground_friction: f32,
    pub stop_speed: f32,
    pub ground_acceleration: f32,
    pub air_acceleration: f32,
    pub air_speed_limit: f32,
    pub max_speed: f32,
    pub slide_friction: f32,
    pub slide_duration: f32,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            ground_friction: 6.0,
            stop_speed: 100.0,
            ground_acceleration: 18.0,
            air_acceleration: 8.0,
            air_speed_limit: 90.0,
            max_speed: 520.0,
            slide_friction: 1.2,
            slide_duration: 1.1,
        }
    }
}
impl Settings {
    pub fn sanitized(self) -> Self {
        fn bounded(value: f32, default: f32, min: f32, max: f32) -> f32 {
            if value.is_finite() {
                value.clamp(min, max)
            } else {
                default
            }
        }
        let d = Self::default();
        Self {
            ground_friction: bounded(self.ground_friction, d.ground_friction, 0.5, 16.0),
            stop_speed: bounded(self.stop_speed, d.stop_speed, 10.0, 240.0),
            ground_acceleration: bounded(
                self.ground_acceleration,
                d.ground_acceleration,
                1.0,
                40.0,
            ),
            air_acceleration: bounded(self.air_acceleration, d.air_acceleration, 0.5, 24.0),
            air_speed_limit: bounded(self.air_speed_limit, d.air_speed_limit, 15.0, 180.0),
            max_speed: bounded(self.max_speed, d.max_speed, 240.0, 900.0),
            slide_friction: bounded(self.slide_friction, d.slide_friction, 0.25, 8.0),
            slide_duration: bounded(self.slide_duration, d.slide_duration, 0.2, 2.0),
        }
    }
}
