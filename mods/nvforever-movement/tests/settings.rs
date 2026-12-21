// SPDX-License-Identifier: GPL-3.0-only
use nvforever_movement::settings::Settings;

#[test]
fn defaults_are_stable_and_every_field_is_bounded() {
    let d = Settings::default();
    assert_eq!(d.sanitized(), d);
    for value in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        assert_eq!(
            Settings {
                ground_friction: value,
                ..d
            }
            .sanitized()
            .ground_friction,
            d.ground_friction
        );
    }
    assert_eq!(
        Settings {
            ground_friction: -1000.,
            ..d
        }
        .sanitized()
        .ground_friction,
        0.5
    );
    assert_eq!(
        Settings {
            ground_friction: 10000.,
            ..d
        }
        .sanitized()
        .ground_friction,
        16.0
    );
    for value in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        assert_eq!(
            Settings {
                stop_speed: value,
                ..d
            }
            .sanitized()
            .stop_speed,
            d.stop_speed
        );
    }
    assert_eq!(
        Settings {
            stop_speed: -1000.,
            ..d
        }
        .sanitized()
        .stop_speed,
        10.0
    );
    assert_eq!(
        Settings {
            stop_speed: 10000.,
            ..d
        }
        .sanitized()
        .stop_speed,
        240.0
    );
    for value in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        assert_eq!(
            Settings {
                ground_acceleration: value,
                ..d
            }
            .sanitized()
            .ground_acceleration,
            d.ground_acceleration
        );
    }
    assert_eq!(
        Settings {
            ground_acceleration: -1000.,
            ..d
        }
        .sanitized()
        .ground_acceleration,
        1.0
    );
    assert_eq!(
        Settings {
            ground_acceleration: 10000.,
            ..d
        }
        .sanitized()
        .ground_acceleration,
        40.0
    );
    for value in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        assert_eq!(
            Settings {
                air_acceleration: value,
                ..d
            }
            .sanitized()
            .air_acceleration,
            d.air_acceleration
        );
    }
    assert_eq!(
        Settings {
            air_acceleration: -1000.,
            ..d
        }
        .sanitized()
        .air_acceleration,
        0.5
    );
    assert_eq!(
        Settings {
            air_acceleration: 10000.,
            ..d
        }
        .sanitized()
        .air_acceleration,
        24.0
    );
    for value in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        assert_eq!(
            Settings {
                air_speed_limit: value,
                ..d
            }
            .sanitized()
            .air_speed_limit,
            d.air_speed_limit
        );
    }
    assert_eq!(
        Settings {
            air_speed_limit: -1000.,
            ..d
        }
        .sanitized()
        .air_speed_limit,
        15.0
    );
    assert_eq!(
        Settings {
            air_speed_limit: 10000.,
            ..d
        }
        .sanitized()
        .air_speed_limit,
        180.0
    );
    for value in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        assert_eq!(
            Settings {
                max_speed: value,
                ..d
            }
            .sanitized()
            .max_speed,
            d.max_speed
        );
    }
    assert_eq!(
        Settings {
            max_speed: -1000.,
            ..d
        }
        .sanitized()
        .max_speed,
        240.0
    );
    assert_eq!(
        Settings {
            max_speed: 10000.,
            ..d
        }
        .sanitized()
        .max_speed,
        900.0
    );
    for value in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        assert_eq!(
            Settings {
                slide_friction: value,
                ..d
            }
            .sanitized()
            .slide_friction,
            d.slide_friction
        );
    }
    assert_eq!(
        Settings {
            slide_friction: -1000.,
            ..d
        }
        .sanitized()
        .slide_friction,
        0.25
    );
    assert_eq!(
        Settings {
            slide_friction: 10000.,
            ..d
        }
        .sanitized()
        .slide_friction,
        8.0
    );
    for value in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        assert_eq!(
            Settings {
                slide_duration: value,
                ..d
            }
            .sanitized()
            .slide_duration,
            d.slide_duration
        );
    }
    assert_eq!(
        Settings {
            slide_duration: -1000.,
            ..d
        }
        .sanitized()
        .slide_duration,
        0.2
    );
    assert_eq!(
        Settings {
            slide_duration: 10000.,
            ..d
        }
        .sanitized()
        .slide_duration,
        2.0
    );
}
