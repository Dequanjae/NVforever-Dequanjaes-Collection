use nvforever_delirium::{controller::BodyInput, original_adapter::{Controller, FrameInput, HitInput, Phase}, original_controller};

fn bodies() -> Vec<BodyInput> {
    [("Bip01 Pelvis", -1, [0., 0., 1.]), ("Bip01 Spine", 0, [0., 0., 1.4]),
     ("Bip01 L Foot", 0, [-0.18, 0., 0.1]), ("Bip01 R Foot", 0, [0.18, 0., 0.1])]
        .into_iter().map(|(name, parent, pos)| BodyInput {
            name: name.into(), parent, pos, mass: 10., rot: [0., 0., 0., 1.], lin_vel: [0.; 3], ang_vel: [0.; 3],
        }).collect()
}
fn frame(bodies: &[BodyInput]) -> FrameInput<'_> {
    FrameInput { bodies, contacts: &[], hit: None, dt: 1. / 60., dead: false, suspended: false, grounded: true }
}
#[test]
fn archived_original_adapter_matches_original_core_and_allows_independent_instances() {
    let b = bodies();
    let mut a = Controller::new(&b).unwrap();
    let mut other = Controller::new(&b).unwrap();
    let mut core = original_controller::Controller::new(&b).unwrap();
    let shot = HitInput { point: [0., 0., 1.4], direction: [1., 0., 0.], delta_velocity: 0.6, body_part: 1 };
    let input = || { let mut f = frame(&b); f.hit = Some(shot); f };
    let actual = a.step(input()).unwrap();
    let expected = core.step(input()).unwrap();
    assert_eq!(actual.phase, Phase::Reacting);
    assert!(actual.active);
    assert!(!actual.root_dynamic, "upright combat keeps the native pelvis anchored");
    assert!(actual.joints.iter().any(|j| j.torque.iter().any(|x| x.abs() > 0.001)));
    assert_eq!(actual.joints.iter().map(|j| (j.body, j.torque)).collect::<Vec<_>>(),
               expected.joints.iter().map(|j| (j.body, j.torque)).collect::<Vec<_>>());
    let idle = other.step(frame(&b)).unwrap();
    assert_eq!(idle.phase, Phase::Balancing);
    assert!(!idle.active);
    assert!(idle.joints.iter().all(|j| j.torque == [0.; 3]));
}
#[test]
fn suspension_death_and_invalid_feedback_keep_safe_contracts() {
    let b = bodies();
    let mut c = Controller::new(&b).unwrap();
    let mut input = frame(&b); input.suspended = true;
    let out = c.step(input).unwrap();
    assert_eq!(out.phase, Phase::Suspended);
    assert!(!out.active && !out.root_dynamic);
    let mut input = frame(&b); input.dead = true;
    assert_eq!(c.step(input).unwrap().phase, Phase::Dead);
    let out = c.step(frame(&b)).unwrap();
    assert_eq!(out.phase, Phase::Dead);
    assert!(!out.active && out.root_dynamic);
    assert!(out.joints.iter().all(|j| j.torque == [0.; 3]));
    let mut other = Controller::new(&b).unwrap();
    let mut input = frame(&b); input.dt = f32::NAN;
    assert!(other.step(input).is_err());
    assert!(other.step(frame(&b)).is_err());
    assert!(Controller::new(&[]).is_err());
}
#[test]
fn fallen_actor_uses_native_clip_fallback_and_never_recovers_after_death() {
    let mut b = bodies();
    let mut c = Controller::new(&b).unwrap();
    c.set_recovery_duration(0.2).unwrap();
    for body in &mut b { body.rot = [1., 0., 0., 0.]; }
    let mut out = c.step(frame(&b)).unwrap();
    assert_eq!(out.phase, Phase::Falling);
    for _ in 0..40 { out = c.step(frame(&b)).unwrap(); }
    assert_eq!(out.phase, Phase::Recovering);
    assert!(!out.active && !out.root_dynamic);
    assert!(out.joints.iter().all(|j| j.torque == [0.; 3]));
    let mut input = frame(&b); input.dead = true;
    assert_eq!(c.step(input).unwrap().phase, Phase::Dead);
    for _ in 0..30 { assert_eq!(c.step(frame(&b)).unwrap().phase, Phase::Dead); }
}
