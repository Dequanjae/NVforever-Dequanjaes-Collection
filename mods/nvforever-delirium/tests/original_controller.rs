#[path = "../src/controller.rs"]
mod controller;
#[path = "../src/original_controller.rs"]
mod original_controller;
use controller::BodyInput;
use original_controller::*;

fn bodies() -> Vec<BodyInput> {
    [
        ("Bip01 Pelvis", -1, [0., 0., 1.]),
        ("Bip01 Spine", 0, [0., 0., 1.4]),
        ("Bip01 L Foot", 0, [-0.18, 0., 0.1]),
        ("Bip01 R Foot", 0, [0.18, 0., 0.1]),
        ("Bip01 L Hand", 1, [-0.4, 0., 1.3]),
        ("Bip01 R Hand", 1, [0.4, 0., 1.3]),
    ]
    .into_iter()
    .map(|(name, parent, pos)| BodyInput {
        name: name.into(),
        parent,
        mass: 10.,
        pos,
        rot: [0., 0., 0., 1.],
        lin_vel: [0.; 3],
        ang_vel: [0.; 3],
    })
    .collect()
}
fn shot() -> HitInput {
    HitInput {
        point: [0., 0., 1.4],
        direction: [1., 0., 0.],
        delta_velocity: 0.6,
        body_part: 1,
    }
}
fn frame<'a>(
    bodies: &'a [BodyInput],
    contacts: &'a [ContactInput],
    hit: Option<HitInput>,
) -> FrameInput<'a> {
    FrameInput {
        bodies,
        contacts,
        hit,
        dt: 1. / 60.,
        dead: false,
        suspended: false,
        grounded: true,
    }
}
#[test]
fn hit_generates_real_bounded_muscle_torque_without_replaying_the_bullet() {
    let b = bodies();
    let mut c = Controller::new(&b).unwrap();
    let out = c.step(frame(&b, &[], Some(shot()))).unwrap();
    assert_eq!(out.phase, Phase::Reacting);
    assert!(
        out.joints
            .iter()
            .any(|j| j.torque.iter().any(|x| x.abs() > 0.001)),
        "hit must change muscle drives, not just a phase label"
    );
    assert!(
        out.joints
            .iter()
            .all(|j| j.torque.iter().map(|x| x * x).sum::<f32>().sqrt() <= 80.001)
    );
    assert!(out.forces.iter().all(|f| f.force == [0.; 3]),);
}

#[test]
fn controllers_are_independent_and_the_weapon_hand_is_not_overridden_by_a_torso_hit() {
    let b = bodies();
    let mut a = Controller::new(&b).unwrap();
    let mut other = Controller::new(&b).unwrap();
    let hit = a.step(frame(&b, &[], Some(shot()))).unwrap();
    let idle = other.step(frame(&b, &[], None)).unwrap();
    assert_eq!(idle.phase, Phase::Balancing);
    assert!(idle.joints.iter().all(|j| j.torque == [0.; 3]));
    assert_eq!(
        hit.joints.iter().find(|j| j.body == 5).unwrap().torque,
        [0.; 3]
    );
}

#[test]
fn death_is_terminal_and_emits_no_muscle_drives() {
    let b = bodies();
    let mut c = Controller::new(&b).unwrap();
    c.step(frame(&b, &[], Some(shot()))).unwrap();
    let mut input = frame(&b, &[], None);
    input.dead = true;
    let out = c.step(input).unwrap();
    assert_eq!(out.phase, Phase::Dead);
    assert!(out.joints.iter().all(|j| j.torque == [0.; 3]));
    assert_eq!(
        c.step(frame(&b, &[], Some(shot()))).unwrap().phase,
        Phase::Dead
    );
}

#[test]
fn invalid_feedback_latches_failure_until_recreated() {
    let b = bodies();
    let mut c = Controller::new(&b).unwrap();
    let mut input = frame(&b, &[], None);
    input.dt = f32::NAN;
    assert!(c.step(input).is_err());
    assert!(c.step(frame(&b, &[], Some(shot()))).is_err());
    let mut invalid = b.clone();
    invalid[1].parent = 1;
    assert!(Controller::new(&invalid).is_err());
}

#[test]
fn extreme_finite_feedback_is_rejected_before_torque_arithmetic() {
    let mut b = bodies();
    b[1].ang_vel = [f32::MAX; 3];
    assert!(Controller::new(&b).is_err());
}

#[test]
fn supported_reaction_moves_only_one_foot_with_a_bounded_force() {
    let mut b = bodies();
    b[0].lin_vel = [0., 2., 0.];
    b[1].lin_vel = [0., 2., 0.];
    let contacts = [
        ContactInput {
            body: 2,
            point: [-0.18, 0., 0.],
            normal: [0., 0., 1.],
            impulse: 1.,
        },
        ContactInput {
            body: 3,
            point: [0.18, 0., 0.],
            normal: [0., 0., 1.],
            impulse: 1.,
        },
    ];
    let mut c = Controller::new(&b).unwrap();
    let out = c.step(frame(&b, &contacts, Some(shot()))).unwrap();
    let moving: Vec<_> = out
        .forces
        .iter()
        .filter(|f| f.force.iter().any(|x| x.abs() > 0.0001))
        .collect();
    assert_eq!(moving.len(), 1, "one support leg must remain planted");
    assert!([2, 3].contains(&moving[0].body));
    assert!(
        moving[0].force[1] > 0.,
        "corrective foot force must follow the observed loss of balance"
    );
    assert!(moving[0].force.iter().map(|x| x * x).sum::<f32>().sqrt() <= 250.001);
    let no_support = c.step(frame(&b, &[], None)).unwrap();
    assert!(
        no_support.forces.iter().all(|f| f.force == [0.; 3]),
        "cancel the step when support is lost"
    );
}
