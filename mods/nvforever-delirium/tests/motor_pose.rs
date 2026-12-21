use delirium::prelude::{Quat, Vec3};
use nvforever_delirium::{agent_controller::{ContactInput, Controller, FrameInput, HitInput}, controller::BodyInput};

// Independently authored 18-body humanoid fixture; no game-derived geometry.
// Nonidentity rotations exercise bind/facing inversion and the native servo bound.
fn stock18() -> Vec<BodyInput> {
    let parts = [
        ("NonAccum", -1, 12.0, [0.,0.,1.02]),
        ("L Thigh", 0, 5.0, [-0.14,0.,0.82]),
        ("L Calf", 1, 3.0, [-0.14,0.,0.46]),
        ("L Foot", 2, 2.0, [-0.14,-0.10,0.10]),
        ("R Thigh", 0, 5.0, [0.14,0.,0.82]),
        ("R Calf", 4, 3.0, [0.14,0.,0.46]),
        ("R Foot", 5, 2.0, [0.14,-0.10,0.10]),
        ("Spine", 0, 6.0, [0.,0.,1.16]),
        ("Spine1", 7, 7.0, [0.,0.,1.32]),
        ("Spine2", 8, 6.0, [0.,0.,1.48]),
        ("Neck1", 9, 2.0, [0.,0.,1.63]),
        ("Head", 10, 4.0, [0.,0.,1.78]),
        ("L UpperArm", 9, 3.0, [-0.35,0.,1.48]),
        ("L Forearm", 12, 2.0, [-0.55,0.,1.29]),
        ("L Hand", 13, 1.0, [-0.68,0.,1.12]),
        ("R UpperArm", 9, 3.0, [0.35,0.,1.48]),
        ("R Forearm", 15, 2.0, [0.55,0.,1.29]),
        ("R Hand", 16, 1.0, [0.68,0.,1.12]),
    ];
    parts.into_iter().enumerate().map(|(i, (name, parent, mass, pos))| BodyInput {
        name: format!("Bip01 {name}"), parent, pos, mass,
        rot: (Quat::from_rotation_z(0.4) * Quat::from_rotation_x(i as f32 * 0.09)).to_array(),
        lin_vel: [0.;3], ang_vel: [0.;3],
    }).collect()
}
fn frame<'a>(b: &'a [BodyInput], contacts: &'a [ContactInput]) -> FrameInput<'a> {
    FrameInput { bodies:b, contacts, hit:None, dt:1./60., dead:false, suspended:false, grounded:true }
}
#[test]
fn stock18_desired_pose_is_finite_bounded_and_lifecycle_safe() {
    // One test owns this binary's immutable global definition slot.
    let mut b = stock18();
    let mut ctl = Controller::new(&b).unwrap();
    assert!(ctl.motor_targets(&b).unwrap().is_empty());
    let contacts: Vec<_> = [3,6].into_iter().map(|i| ContactInput {
        body:i as u16, point:b[i].pos, normal:[0.,0.,1.], impulse:1.,
    }).collect();
    let mut f = frame(&b, &contacts);
    f.hit = Some(HitInput {point:b[14].pos, direction:[1.,0.,0.], delta_velocity:0.5, body_part:14});
    assert!(ctl.step(f).unwrap().active);
    let first = ctl.motor_targets(&b).unwrap();
    assert_eq!(first.len(),17);
    for step in 0..30 {
        if step > 0 { ctl.step(frame(&b, &contacts)).unwrap(); }
        let motors = ctl.motor_targets(&b).unwrap();
        assert_eq!(motors.len(),17);
        for (index, m) in motors.iter().enumerate() {
            assert_eq!(m.body as usize, index+1);
            let i = m.body as usize;
            let q = Quat::from_array(m.rot);
            let current = Quat::from_array(b[b[i].parent as usize].rot).inverse() * Quat::from_array(b[i].rot);
            assert!(q.is_finite() && (q.length_squared()-1.).abs() < 1e-5);
            assert!(2. * q.dot(current).abs().clamp(0.,1.).acos() <= 0.2501);
            assert_eq!((m.stiffness,m.damping,m.max_torque),(30.,6.,20.));
        }
        // Actual host feedback may disagree strongly; the bound stays relative to it.
        b[14].rot = (Quat::from_rotation_y(0.12) * Quat::from_array(b[14].rot)).normalize().to_array();
    }
    assert!(first.iter().any(|m| {
        let i = m.body as usize;
        let initial = stock18();
        let current = Quat::from_array(initial[initial[i].parent as usize].rot).inverse() * Quat::from_array(initial[i].rot);
        Quat::from_array(m.rot).dot(current).abs() < 0.99999
    }), "actual Agent desired angles must produce a nontrivial target");
    for mode in 0..5 {
        let mut bad = b.clone();
        match mode {
            0 => bad[2].rot = [0.;4],
            1 => bad[2].pos[0] = f32::NAN,
            2 => bad[2].ang_vel = Vec3::splat(f32::INFINITY).to_array(),
            3 => bad[2].name = "wrong layout".into(),
            _ => bad[2].parent = 2,
        }
        assert!(ctl.motor_targets(&bad).is_err());
    }
    assert!(ctl.motor_targets(&[]).is_err());
    let mut f = frame(&b, &contacts); f.suspended = true;
    ctl.step(f).unwrap();
    assert!(ctl.motor_targets(&b).unwrap().is_empty());
    let mut f = frame(&b, &contacts); f.dead = true;
    ctl.step(f).unwrap();
    assert!(ctl.motor_targets(&b).unwrap().is_empty());
    ctl.step(frame(&b, &contacts)).unwrap();
    assert!(ctl.motor_targets(&b).unwrap().is_empty());
    let mut other = Controller::new(&stock18()).unwrap();
    let mut f = frame(&b, &contacts); f.dt = f32::NAN;
    assert!(other.step(f).is_err());
    assert!(other.motor_targets(&b).is_err());
}
