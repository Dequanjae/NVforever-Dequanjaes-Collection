// SPDX-License-Identifier: GPL-3.0-only
//! Deterministic controller-contract tests. These fixtures are NOT host/gameplay evidence.
use nvforever_movement::controller::*;
#[derive(Default)]
struct Fixture {
    blocked: bool,
    error: bool,
    no_support: bool,
    ledge: Option<Ledge>,
    sweeps: Vec<(V, V)>,
}
impl World for Fixture {
    fn clear(&mut self, a: V, b: V) -> Result<bool, String> {
        self.sweeps.push((a, b));
        if self.error {
            Err("query unavailable".into())
        } else {
            Ok(!self.blocked)
        }
    }
    fn supported(&mut self, _: V) -> Result<bool, String> {
        if self.error {
            Err("query unavailable".into())
        } else {
            Ok(!self.no_support)
        }
    }
    fn ledge(&mut self, _: V, _: V) -> Result<Option<Ledge>, String> {
        if self.error {
            Err("query unavailable".into())
        } else {
            Ok(self.ledge)
        }
    }
}
fn ground() -> Input {
    Input {
        grounded: true,
        wish: V(0., 308., 0.),
        ..Input::default()
    }
}
#[test]
fn projection_acceleration_and_strafe_gain() {
    let v = accelerate(V(300., 0., 0.), V(0., 300., 0.), 1.5, 1. / 60., 45.);
    assert!(v.len() > 300. && v.1 > 0. && v.1 <= 45.);
    assert_eq!(
        accelerate(V(0., 400., 0.), V(0., 300., 0.), 10., 1., 300.),
        V(0., 400., 0.)
    );
}
#[test]
fn ground_accelerates_then_friction_stops() {
    let mut c = Controller::default();
    let mut f = Fixture::default();
    let mut i = ground();
    for _ in 0..120 {
        let o = c.step(1. / 60., i, &mut f);
        assert!(!o.pass);
        i.velocity = o.displacement * 60.;
        i.pos = i.pos + o.displacement;
    }
    assert!((i.velocity.len() - 308.).abs() < 0.1);
    i.wish = V::default();
    for _ in 0..120 {
        let o = c.step(1. / 60., i, &mut f);
        i.velocity = o.displacement * 60.;
        i.pos = i.pos + o.displacement;
    }
    assert_eq!(i.velocity, V::default());
    assert!(f.sweeps.is_empty());
}
#[test]
fn air_uses_only_xy_impulse_preserving_jump_gravity_and_collision() {
    let mut c = Controller::default();
    let mut f = Fixture::default();
    let i = Input {
        velocity: V(300., 0., -200.),
        wish: V(0., 308., 0.),
        ..Input::default()
    };
    let o = c.step(1. / 60., i, &mut f);
    assert!(o.air_impulse.1 > 0.);
    assert_eq!(o.air_impulse.2, 0.);
    assert!(!o.pass);
    assert_eq!(o.displacement, V::default());
    assert_eq!(c.mode, Mode::Air);
}
#[test]
fn native_jump_keeps_z_native_and_cannot_skip_landing_friction() {
    let mut c = Controller::default();
    let mut f = Fixture::default();
    let i = Input {
        velocity: V(400., 0., 0.),
        wish: V::default(),
        jump: true,
        ..ground()
    };
    let o = c.step(1. / 60., i, &mut f);
    assert!((o.displacement.0 * 60. - 360.).abs() < 0.01);
    assert_eq!(o.displacement.2, 0.);
    assert_eq!(o.event, "jump-native");
    assert!(!o.pass);
}
#[test]
fn crouch_slide_requires_native_crouch_edge_and_exit_is_clean() {
    let mut c = Controller::default();
    let mut f = Fixture::default();
    let mut i = Input {
        crouch: true,
        velocity: V(0., 350., 0.),
        ..ground()
    };
    assert_eq!(c.step(1. / 60., i, &mut f).event, "slide-start");
    assert_eq!(c.mode, Mode::Slide);
    i.velocity = c.velocity;
    let o = c.step(1. / 60., i, &mut f);
    assert_eq!(c.mode, Mode::Slide);
    assert!(o.view_drop > 0.);
    assert!(!o.pass);
    i.crouch = false;
    c.step(1. / 60., i, &mut f);
    assert_eq!(c.mode, Mode::Ground);
    let mut c = Controller::default();
    c.step(
        1. / 60.,
        Input {
            crouch: true,
            wish: V(0., 50., 0.),
            ..ground()
        },
        &mut f,
    );
    assert_eq!(c.mode, Mode::Crouch);
}
#[test]
fn vault_is_entirely_swept_then_rechecked_each_frame() {
    let mut c = Controller::default();
    let mut f = Fixture {
        ledge: Some(Ledge {
            target: V(0., 60., 50.),
            height: 50.,
        }),
        ..Fixture::default()
    };
    let mut i = Input {
        jump: true,
        ..ground()
    };
    let o = c.step(1. / 60., i, &mut f);
    assert_eq!(c.mode, Mode::Vault);
    assert_eq!(o.event, "vault-start");
    assert!(o.pass);
    assert_eq!(f.sweeps.len(), 3);
    i.pos = i.pos + o.displacement;
    i.jump = false;
    for _ in 0..100 {
        let n = f.sweeps.len();
        let o = c.step(1. / 60., i, &mut f);
        assert!(o.pass);
        assert!(f.sweeps.len() > n);
        assert!(o.displacement.len() <= 320. / 60. + 0.01);
        i.pos = i.pos + o.displacement;
        if o.event == "traversal-land" {
            break;
        }
    }
    assert_eq!(c.mode, Mode::Ground);
    assert!((i.pos - V(0., 60., 52.)).len() < 0.01);
}
#[test]
fn blocked_or_error_queries_never_authorize_pass() {
    for error in [false, true] {
        let mut c = Controller::default();
        let mut f = Fixture {
            blocked: true,
            error,
            ledge: Some(Ledge {
                target: V(0., 60., 50.),
                height: 50.,
            }),
            ..Fixture::default()
        };
        let o = c.step(
            1. / 60.,
            Input {
                jump: true,
                ..ground()
            },
            &mut f,
        );
        assert!(!o.pass);
        assert_ne!(c.mode, Mode::Vault);
        c.mode = Mode::Vault;
        c.target = V(0., 60., 50.);
        c.apex = 54.;
        let o = c.step(1. / 60., ground(), &mut f);
        assert!(!o.pass);
        assert_ne!(c.mode, Mode::Vault);
    }
}
#[test]
fn ledge_grab_hold_climb_and_drop() {
    let mut c = Controller::default();
    let mut f = Fixture {
        ledge: Some(Ledge {
            target: V(0., 58., 120.),
            height: 120.,
        }),
        ..Fixture::default()
    };
    let mut i = Input {
        jump: true,
        ..Input::default()
    };
    let o = c.step(1. / 60., i, &mut f);
    assert_eq!(c.mode, Mode::LedgeGrab);
    assert!(o.pass);
    assert!(o.displacement.len() <= 320. / 60. + 0.01);
    i.pos = i.pos + o.displacement;
    i.jump = false;
    for _ in 0..10 {
        let o = c.step(1. / 60., i, &mut f);
        assert!(o.pass);
        i.pos = i.pos + o.displacement;
    }
    i.jump = true;
    let o = c.step(1. / 60., i, &mut f);
    assert_eq!(c.mode, Mode::Climb);
    assert!(o.pass);
    i.pos = i.pos + o.displacement;
    i.jump = false;
    for _ in 0..100 {
        let o = c.step(1. / 60., i, &mut f);
        assert!(o.pass);
        i.pos = i.pos + o.displacement;
        if o.event == "traversal-land" {
            break;
        }
    }
    assert_eq!(c.mode, Mode::Ground);
    let mut c = Controller::default();
    i = Input {
        jump: true,
        ..Input::default()
    };
    c.step(1. / 60., i, &mut f);
    i.jump = false;
    i.crouch = true;
    let o = c.step(1. / 60., i, &mut f);
    assert_eq!(o.event, "ledge-drop");
    assert!(!o.pass);
}
#[test]
fn lost_support_or_moving_obstruction_aborts_hang() {
    for support in [false, true] {
        let mut c = Controller {
            mode: Mode::LedgeGrab,
            target: V(0., 58., 120.),
            ..Controller::default()
        };
        let mut f = Fixture {
            blocked: support,
            no_support: !support,
            ..Fixture::default()
        };
        let o = c.step(1. / 60., Input::default(), &mut f);
        assert!(!o.pass);
        assert_ne!(c.mode, Mode::LedgeGrab);
    }
}
#[test]
fn suspension_bad_numeric_and_hitch_yield_native() {
    for dt in [0., f32::NAN, 1.] {
        let mut c = Controller::default();
        assert!(c.step(dt, ground(), &mut Fixture::default()).native);
    }
    for i in [
        Input {
            suspended: true,
            ..ground()
        },
        Input {
            pos: V(f32::NAN, 0., 0.),
            ..ground()
        },
    ] {
        let mut c = Controller {
            mode: Mode::Vault,
            ..Controller::default()
        };
        let o = c.step(1. / 60., i, &mut Fixture::default());
        assert!(o.native);
        assert!(!o.pass);
    }
}
#[test]
fn teleport_discards_traversal_and_opaque_state_is_bounded() {
    let mut c = Controller {
        initialized: true,
        mode: Mode::Vault,
        target: V(0., 50., 50.),
        ..Controller::default()
    };
    let o = c.step(
        1. / 60.,
        Input {
            pos: V(1000., 1000., 1000.),
            ..ground()
        },
        &mut Fixture::default(),
    );
    assert!(!o.pass);
    assert_eq!(c.mode, Mode::Ground);
    assert_eq!(c.encode().len(), 56);
    let d = Controller::decode(&c.encode());
    assert_eq!(d.mode, c.mode);
    assert_eq!(d.last_pos, c.last_pos);
    for b in [vec![], vec![0; 56], vec![255; 10000]] {
        assert!(!Controller::decode(&b).initialized);
    }
    let mut bad = c.encode();
    bad[8..12].copy_from_slice(&f32::NAN.to_le_bytes());
    assert!(!Controller::decode(&bad).initialized);
}

#[test]
fn analog_strength_and_invalid_host_input_are_preserved() {
    assert_eq!(
        analog_wish(V(0., 150., 0.), Some((0.25, 308.))),
        V(0., 77., 0.)
    );
    assert_eq!(analog_wish(V(0., 308., 0.), None), V(0., 308., 0.));
    assert!(!analog_wish(V(0., 1., 0.), Some((f32::NAN, 308.))).finite());
    let mut c = Controller::default();
    let o = c.step(
        1. / 60.,
        Input {
            wish: analog_wish(V(0., 1., 0.), Some((0.25, 308.))),
            ..ground()
        },
        &mut Fixture::default(),
    );
    assert!(o.displacement.len() * 60. <= 77.);
}

#[test]
fn held_jump_cannot_auto_climb_and_repress_climbs() {
    let mut c = Controller::default();
    let mut f = Fixture {
        ledge: Some(Ledge {
            target: V(0., 58., 120.),
            height: 120.,
        }),
        ..Fixture::default()
    };
    let mut i = Input {
        jump: true,
        ..Input::default()
    };
    for _ in 0..20 {
        let o = c.step(1. / 60., i, &mut f);
        i.pos = i.pos + o.displacement;
        assert_eq!(c.mode, Mode::LedgeGrab);
    }
    i.jump = false;
    c.step(1. / 60., i, &mut f);
    i.jump = true;
    c.step(1. / 60., i, &mut f);
    assert_eq!(c.mode, Mode::Climb);
}

#[test]
fn changing_air_strafe_never_runs_away_and_jump_never_adds_z() {
    let mut c = Controller::default();
    let mut i = Input {
        velocity: V(400., 0., -100.),
        ..Input::default()
    };
    for n in 0..10000 {
        let a = n as f32 * 0.17;
        i.wish = V(a.sin() * 400., a.cos() * 400., 0.);
        i.jump = n % 2 == 0;
        let o = c.step(1. / 60., i, &mut Fixture::default());
        i.velocity = i.velocity + o.air_impulse;
        assert!(
            i.velocity.flat().len()
                <= nvforever_movement::settings::Settings::default().max_speed + 0.01
        );
        assert_eq!(i.velocity.2, -100.);
        assert!(!o.pass);
    }
}

#[test]
fn crouching_without_movement_request_does_not_start_slide() {
    let mut c = Controller::default();
    c.step(
        1. / 60.,
        Input {
            crouch: true,
            velocity: V(0., 350., 0.),
            wish: V::default(),
            ..ground()
        },
        &mut Fixture::default(),
    );
    assert_eq!(c.mode, Mode::Crouch);
}

#[test]
fn old_state_and_corrupt_jump_edge_are_rejected() {
    let c = Controller {
        initialized: true,
        was_jump: true,
        ..Controller::default()
    };
    assert!(Controller::decode(&c.encode()).was_jump);
    let mut old = c.encode();
    old[2] = 1;
    assert!(!Controller::decode(&old).initialized);
    let mut corrupt = c.encode();
    corrupt[7] = 2;
    assert!(!Controller::decode(&corrupt).initialized);
}

use nvforever_movement::settings::Settings;

fn tuned_velocity(i: Input, settings: Settings) -> V {
    let o = Controller::default().step_tuned(1. / 60., i, &mut Fixture::default(), settings);
    if i.grounded {
        o.displacement * 60.
    } else {
        i.velocity + o.air_impulse
    }
}

#[test]
fn every_physics_slider_changes_velocity_not_just_state() {
    let d = Settings::default();
    let coasting = Input {
        velocity: V(0., 300., 0.),
        wish: V::default(),
        ..ground()
    };
    assert!(
        tuned_velocity(
            coasting,
            Settings {
                ground_friction: 12.,
                ..d
            }
        )
        .len()
            < tuned_velocity(
                coasting,
                Settings {
                    ground_friction: 2.,
                    ..d
                }
            )
            .len()
    );
    let slow = Input {
        velocity: V(0., 50., 0.),
        ..coasting
    };
    assert!(
        tuned_velocity(
            slow,
            Settings {
                stop_speed: 200.,
                ..d
            }
        )
        .len()
            < tuned_velocity(
                slow,
                Settings {
                    stop_speed: 20.,
                    ..d
                }
            )
            .len()
    );
    assert!(
        tuned_velocity(
            ground(),
            Settings {
                ground_acceleration: 30.,
                ..d
            }
        )
        .len()
            > tuned_velocity(
                ground(),
                Settings {
                    ground_acceleration: 3.,
                    ..d
                }
            )
            .len()
    );
    let air = Input {
        velocity: V(300., 0., -200.),
        wish: V(0., 308., 0.),
        ..Input::default()
    };
    assert!(
        tuned_velocity(
            air,
            Settings {
                air_acceleration: 12.,
                ..d
            }
        )
        .1 > tuned_velocity(
            air,
            Settings {
                air_acceleration: 1.,
                ..d
            }
        )
        .1
    );
    assert!(
        tuned_velocity(
            air,
            Settings {
                air_speed_limit: 90.,
                ..d
            }
        )
        .1 > tuned_velocity(
            air,
            Settings {
                air_speed_limit: 15.,
                ..d
            }
        )
        .1
    );
    let fast = Input {
        velocity: V(0., 700., 0.),
        ..coasting
    };
    assert!(
        tuned_velocity(
            fast,
            Settings {
                max_speed: 650.,
                ..d
            }
        )
        .len()
            > tuned_velocity(
                fast,
                Settings {
                    max_speed: 300.,
                    ..d
                }
            )
            .len()
    );
    let slide = Input {
        velocity: V(0., 350., 0.),
        crouch: true,
        ..coasting
    };
    let slide_speed = |settings: Settings, timer| {
        let mut c = Controller {
            mode: Mode::Slide,
            timer,
            was_crouched: true,
            ..Controller::default()
        };
        c.step_tuned(1. / 60., slide, &mut Fixture::default(), settings)
            .displacement
            .len()
            * 60.
    };
    assert!(
        slide_speed(
            Settings {
                slide_friction: 6.,
                ..d
            },
            0.1
        ) < slide_speed(
            Settings {
                slide_friction: 0.5,
                ..d
            },
            0.1
        )
    );
    assert!(
        slide_speed(
            Settings {
                slide_duration: 1.5,
                ..d
            },
            0.5
        ) > slide_speed(
            Settings {
                slide_duration: 0.2,
                ..d
            },
            0.5
        )
    );
}

#[test]
fn release_stopping_distance_and_air_response_are_measured() {
    let stopping = |friction| {
        let mut c = Controller::default();
        let mut i = Input {
            velocity: V(0., 308., 0.),
            wish: V::default(),
            ..ground()
        };
        let mut frames = 0;
        while i.velocity.len() > 0.001 && frames < 1200 {
            let o = c.step_tuned(
                1. / 60.,
                i,
                &mut Fixture::default(),
                Settings {
                    ground_friction: friction,
                    ..Settings::default()
                },
            );
            i.pos = i.pos + o.displacement;
            i.velocity = o.displacement * 60.;
            frames += 1;
        }
        assert!(frames < 1200);
        (i.pos.1, frames)
    };
    let low = stopping(2.);
    let high = stopping(12.);
    println!("release from 308: friction=2 distance={:.3} frames={}; friction=12 distance={:.3} frames={}", low.0, low.1, high.0, high.1);
    assert!(low.0 > high.0 * 3. && low.1 > high.1 * 3);
    let air = Input {
        velocity: V(300., 0., -200.),
        wish: V(0., 308., 0.),
        ..Input::default()
    };
    let slow = tuned_velocity(
        air,
        Settings {
            air_acceleration: 1.,
            ..Settings::default()
        },
    );
    let quick = tuned_velocity(
        air,
        Settings {
            air_acceleration: 8.,
            ..Settings::default()
        },
    );
    println!(
        "one-frame perpendicular air response: accel=1 y={:.3}; accel=8 y={:.3}",
        slow.1, quick.1
    );
    assert!(quick.1 > slow.1 * 5.);
    assert_eq!(quick.2, air.velocity.2);
}

#[test]
fn tuned_boundary_sanitizes_and_preserves_native_guard_and_analog() {
    let invalid = Settings {
        ground_friction: f32::NAN,
        air_acceleration: f32::INFINITY,
        ..Settings::default()
    };
    assert_eq!(
        tuned_velocity(ground(), invalid),
        tuned_velocity(ground(), Settings::default())
    );
    let i = Input {
        wish: analog_wish(V(0., 1., 0.), Some((0.25, 308.))),
        ..ground()
    };
    assert!(
        tuned_velocity(
            i,
            Settings {
                ground_acceleration: 40.,
                ..invalid
            }
        )
        .len()
            <= 77.01
    );
    let o = Controller::default().step_tuned(f32::NAN, ground(), &mut Fixture::default(), invalid);
    assert!(o.native && !o.pass);
}
