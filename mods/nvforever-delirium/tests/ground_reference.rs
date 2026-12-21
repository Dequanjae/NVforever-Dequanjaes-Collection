#![allow(dead_code)]
#[path = "../src/agent_controller.rs"]
mod agent_controller;
#[path = "../src/controller.rs"]
mod controller;
#[path = "../src/ground_reference.rs"]
mod ground_reference;

use agent_controller::ContactInput;
use controller::BodyInput;
use delirium::prelude::{Quat, Transform, Vec3};
use ground_reference::GroundReference;

fn fixture() -> (Vec<BodyInput>, Vec<Transform>, Vec<ContactInput>) {
    let bodies: Vec<_> = [[0., 0., 1.], [-0.15, 0., 0.08], [0.15, 0., 0.08]]
        .into_iter()
        .enumerate()
        .map(|(i, pos)| BodyInput {
            name: format!("body{i}"),
            parent: if i == 0 { -1 } else { 0 },
            mass: 10.,
            pos,
            rot: [0., 0., 0., 1.],
            lin_vel: [0.; 3],
            ang_vel: [0.; 3],
        })
        .collect();
    let refs = bodies
        .iter()
        .map(|b| Transform::from_translation(Vec3::from_array(b.pos)))
        .collect();
    let contacts = [1, 2]
        .map(|i| ContactInput {
            body: i,
            point: [bodies[i as usize].pos[0], 0., 0.],
            normal: [0., 0., 1.],
            impulse: 0.,
        })
        .to_vec();
    (bodies, refs, contacts)
}

#[test]
fn ground_lower_support_bias_and_coherent_native_reference() {
    let (b, mut base, c) = fixture();
    base[1].translation.z -= 0.04;
    base[2].translation.z -= 0.14;
    let mut state = GroundReference::default();
    let mut result = base.clone();
    let mut lift = 0.;
    for _ in 0..600 {
        result = base.clone();
        lift = state.apply(&b, &c, &mut result, [1, 2], 1. / 60.).unwrap();
    }
    assert!((lift - 0.07).abs() < 1e-5);
    for (before, after) in base.iter().zip(&result) {
        assert!((after.translation.z - before.translation.z - lift).abs() < 1e-6);
        assert_eq!(before.rotation, after.rotation);
        assert_eq!(before.translation.x, after.translation.x);
        assert_eq!(before.translation.y, after.translation.y);
    }
    // Duplicate manifold points on one foot do not bias the other foot's weight.
    let mut duplicated = c.clone();
    duplicated.extend([c[1]; 8]);
    let mut a = GroundReference::default();
    let mut d = GroundReference::default();
    assert_eq!(
        a.apply(&b, &c, &mut base.clone(), [1, 2], 0.02),
        d.apply(&b, &duplicated, &mut base.clone(), [1, 2], 0.02)
    );
}

#[test]
fn ground_single_support_bounds_smoothing_and_loss_reset() {
    let (b, base, c) = fixture();
    let shifted = |z: f32| {
        let mut refs = base.clone();
        for r in &mut refs {
            r.translation.z += z;
        }
        refs
    };
    let mut up = GroundReference::default();
    let mut down = GroundReference::default();
    let rise = up
        .apply(&b, &c[..1], &mut shifted(-0.8), [1, 2], 0.02)
        .unwrap();
    let drop = down
        .apply(&b, &c[..1], &mut shifted(0.8), [1, 2], 0.02)
        .unwrap();
    assert!(rise > 0. && rise < 0.15 && drop < -rise && drop > -0.15);
    let mut previous = rise;
    for _ in 0..600 {
        let lift = up
            .apply(&b, &c[..1], &mut shifted(-0.8), [1, 2], 0.02)
            .unwrap();
        assert!(lift >= previous && lift <= 0.15);
        previous = lift;
    }
    assert!(
        (previous - 0.15).abs() < 1e-5,
        "single supported foot is not diluted by missing foot"
    );
    let mut unchanged = shifted(-0.8);
    let before = unchanged.clone();
    assert_eq!(up.apply(&b, &[], &mut unchanged, [1, 2], 0.02), Ok(0.));
    assert!(
        unchanged
            .iter()
            .zip(&before)
            .all(|(a, b)| a.translation == b.translation)
    );
    assert_eq!(up.apply(&b, &c, &mut base.clone(), [1, 2], 0.02), Ok(0.));
    // Walls and torso contacts are not standing support; zero-impulse feet are.
    let irrelevant = [
        ContactInput {
            normal: [1., 0., 0.],
            ..c[0]
        },
        ContactInput { body: 0, ..c[1] },
    ];
    assert_eq!(
        up.apply(&b, &irrelevant, &mut shifted(-0.1), [1, 2], 0.02),
        Ok(0.)
    );
}

#[test]
fn ground_measured_local_contact_offset_and_world_translation_invariance() {
    let (mut b, mut refs, mut c) = fixture();
    b[1].rot = Quat::from_rotation_y(0.4).to_array();
    refs[1].rotation = Quat::from_array(b[1].rot);
    let mut state = GroundReference::default();
    assert!(
        state
            .apply(&b, &c[..1], &mut refs.clone(), [1, 2], 0.02)
            .unwrap()
            .abs()
            < 1e-6
    );
    refs[1].translation.z -= 0.1;
    let expected = state
        .apply(&b, &c[..1], &mut refs.clone(), [1, 2], 0.02)
        .unwrap();
    let offset = Vec3::new(12., -9., 3.);
    for body in &mut b {
        body.pos = (Vec3::from_array(body.pos) + offset).to_array();
    }
    for r in &mut refs {
        r.translation += offset;
    }
    for contact in &mut c {
        contact.point = (Vec3::from_array(contact.point) + offset).to_array();
    }
    let actual = GroundReference::default()
        .apply(&b, &c[..1], &mut refs, [1, 2], 0.02)
        .unwrap();
    assert!((expected - actual).abs() < 1e-6);
}

#[test]
fn ground_invalid_input_is_transactional() {
    let (b, mut refs, c) = fixture();
    for r in &mut refs {
        r.translation.z -= 0.1;
    }
    let mut state = GroundReference::default();
    let lift = state
        .apply(&b, &c, &mut refs.clone(), [1, 2], 0.02)
        .unwrap();
    let mut bad = c.clone();
    bad.push(ContactInput { body: 99, ..c[0] });
    let before = refs.clone();
    assert!(state.apply(&b, &bad, &mut refs, [1, 2], 0.02).is_err());
    assert!(
        refs.iter()
            .zip(&before)
            .all(|(a, b)| a.translation == b.translation)
    );
    assert!(state.apply(&b, &c, &mut refs, [1, 2], f32::NAN).is_err());
    assert!(state.apply(&b, &c, &mut refs, [1, 1], 0.02).is_err());
    bad = c.clone();
    bad[0].normal = [0.; 3];
    assert!(state.apply(&b, &bad, &mut refs, [1, 2], 0.02).is_err());
    bad = c.clone();
    bad[0].point[2] = f32::NAN;
    assert!(state.apply(&b, &bad, &mut refs, [1, 2], 0.02).is_err());
    let mut invalid = before.clone();
    invalid[0].rotation = Quat::from_array([0.; 4]);
    assert!(state.apply(&b, &c, &mut invalid, [1, 2], 0.02).is_err());
    let mut fresh = GroundReference::default();
    let _ = fresh
        .apply(&b, &c, &mut before.clone(), [1, 2], 0.02)
        .unwrap();
    assert_eq!(
        state.apply(&b, &c, &mut refs, [1, 2], 0.02),
        fresh.apply(&b, &c, &mut before.clone(), [1, 2], 0.02)
    );
    assert!(lift > 0.);
}
