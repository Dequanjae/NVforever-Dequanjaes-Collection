// SPDX-License-Identifier: GPL-3.0-only
// Pure native harness: rustc --edition=2021 --test tests/animation.rs -o <scratch>/animation-tests
#[path = "../src/animation.rs"]
mod animation;
use animation::{Animator, BonePose, Frame, Mode};

// Synthetic calibration rig, NOT an extracted game asset. Deliberately rotated bone
// bases and non-topological indices exercise bind-derived segment axes.
fn rig() -> (Vec<String>, Vec<i32>, Vec<BonePose>) {
    let names = [
        "Scene Root",
        "Bip01 Pelvis",
        "Bip01 Spine",
        "Bip01 Spine1",
        "Bip01 Head",
        "Bip01 L UpperArm",
        "Bip01 L Forearm",
        "Bip01 L Hand",
        "Bip01 R UpperArm",
        "Bip01 R Forearm",
        "Bip01 R Hand",
        "Bip01 L Thigh",
        "Bip01 L Calf",
        "Bip01 L Foot",
        "Bip01 R Thigh",
        "Bip01 R Calf",
        "Bip01 R Foot",
        "Weapon",
    ];
    let parents = vec![-1, 0, 1, 2, 3, 3, 5, 6, 3, 8, 9, 1, 11, 12, 1, 14, 15, 10];
    let mut rest = vec![BonePose::default(); names.len()];
    rest[0].rot = [0., 0., 0.38268343, 0.9238795];
    for i in [6, 7] {
        rest[i].pos = [-20., 0., 0.];
    }
    for i in [9, 10] {
        rest[i].pos = [20., 0., 0.];
    }
    for i in [12, 13, 15, 16] {
        rest[i].pos = [0., 0., -24.];
    }
    (names.iter().map(|s| s.to_string()).collect(), parents, rest)
}
fn frame(mode: Mode, p: f32) -> Frame {
    Frame {
        mode,
        progress: p,
        dt: 1. / 60.,
        ledge_height: 115.,
    }
}
fn settled(mode: Mode, p: f32) -> Vec<(u32, BonePose)> {
    let (n, pa, r) = rig();
    let mut a = Animator::bind(&n, &pa, &r).unwrap();
    let mut out = Vec::new();
    for _ in 0..60 {
        out = a.sample(frame(mode, p), &r);
    }
    out
}
fn distance(a: &BonePose, b: &BonePose) -> f32 {
    1. - a
        .rot
        .iter()
        .zip(b.rot)
        .map(|(a, b)| a * b)
        .sum::<f32>()
        .abs()
        .min(1.)
}
fn bone(p: &[(u32, BonePose)], i: u32) -> &BonePose {
    &p.iter().find(|(j, _)| *j == i).unwrap().1
}

fn multiply(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    [
        a[3] * b[0] + a[0] * b[3] + a[1] * b[2] - a[2] * b[1],
        a[3] * b[1] - a[0] * b[2] + a[1] * b[3] + a[2] * b[0],
        a[3] * b[2] + a[0] * b[1] - a[1] * b[0] + a[2] * b[3],
        a[3] * b[3] - a[0] * b[0] - a[1] * b[1] - a[2] * b[2],
    ]
}

#[test]
fn native_clip_root_rotation_can_move_into_the_hip_without_turning_the_pose() {
    let (names, parents, rest) = rig();
    let mut native = rest.clone();
    native[0].rot = [0., 0., 0., 1.];
    native[1].rot = multiply(rest[0].rot, rest[1].rot);
    let global = |pose: &[BonePose], index: usize| {
        let mut chain = Vec::new();
        let mut i = index as i32;
        while i >= 0 {
            chain.push(i as usize);
            i = parents[i as usize];
        }
        chain
            .into_iter()
            .rev()
            .fold([0., 0., 0., 1.], |q, j| multiply(q, pose[j].rot))
    };
    for mode in [Mode::Vault, Mode::Slide] {
        let mut a = Animator::bind(&names, &parents, &rest).unwrap();
        let mut b = Animator::bind(&names, &parents, &rest).unwrap();
        let mut pa = rest.clone();
        let mut pb = native.clone();
        for _ in 0..60 {
            for (i, p) in a.sample(frame(mode, 0.4), &rest) {
                pa[i as usize] = p;
            }
            for (i, p) in b.sample(frame(mode, 0.4), &native) {
                pb[i as usize] = p;
            }
        }
        for i in a.bound_indices() {
            let qa = global(&pa, i as usize);
            let qb = global(&pb, i as usize);
            let dot = qa.iter().zip(qb).map(|(a, b)| a * b).sum::<f32>().abs();
            assert!((1.-dot).abs()<1e-4,"{mode:?} bone {i} changed global direction after native root redistribution: {dot}");
        }
    }
}

#[test]
fn all_moves_finite_normalized_position_preserving() {
    let (n, pa, r) = rig();
    let mut a = Animator::bind(&n, &pa, &r).unwrap();
    for mode in [Mode::Vault, Mode::LedgeGrab, Mode::Climb, Mode::Slide] {
        for step in 0..121 {
            let output = a.sample(frame(mode, step as f32 / 120.), &r);
            assert_eq!(output.len(), 15);
            for (i, p) in output {
                assert!(p.rot.iter().all(|x| x.is_finite() && x.abs() <= 1.00001));
                assert!((p.rot.iter().map(|x| x * x).sum::<f32>() - 1.).abs() < 1e-5);
                assert_eq!(p.pos, r[i as usize].pos);
            }
        }
    }
}
#[test]
fn mantle_and_slide_change_real_limb_and_spine_joints() {
    for mode in [Mode::Vault, Mode::Climb, Mode::Slide] {
        let a = settled(mode, 0.1);
        let b = settled(mode, 0.55);
        for i in [2, 5, 6, 11, 12] {
            assert!(
                distance(bone(&a, i), bone(&b, i)) > 0.00001,
                "{mode:?} joint {i} static"
            );
        }
    }
    let a = settled(Mode::LedgeGrab, 0.);
    let b = settled(Mode::LedgeGrab, 1.);
    assert!(distance(bone(&a, 5), bone(&b, 5)) > 0.001);
}
#[test]
fn transparent_inactive_and_unknown_camera_weapon_bones() {
    let (n, pa, r) = rig();
    let mut a = Animator::bind(&n, &pa, &r).unwrap();
    assert!(a.sample(frame(Mode::Inactive, 0.), &r).is_empty());
    let out = a.sample(frame(Mode::Vault, 0.2), &r);
    assert!(out.iter().all(|(i, _)| ![0, 4, 17].contains(i)));
    assert!(!a.bound_indices().contains(&4));
    let unknown = vec!["Camera1st".to_owned(), "Bip01 Looking".to_owned()];
    let mut empty = Animator::bind(&unknown, &[-1, 0], &r[..2]).unwrap();
    assert!(empty.sample(frame(Mode::Slide, 0.3), &r[..2]).is_empty());
}
#[test]
fn weights_enter_exit_and_active_transitions_are_continuous() {
    let (n, pa, r) = rig();
    let mut a = Animator::bind(&n, &pa, &r).unwrap();
    let first = a.sample(frame(Mode::Vault, 0.3), &r);
    assert!(a.weight() > 0. && a.weight() < 0.2);
    let mut last = first;
    for _ in 0..20 {
        last = a.sample(frame(Mode::Vault, 0.3), &r);
    }
    assert_eq!(a.weight(), 1.);
    let mut frozen = frame(Mode::Slide, 0.3);
    frozen.dt = 0.;
    assert_eq!(a.sample(frozen, &r), last);
    let next = a.sample(frame(Mode::Slide, 0.3), &r);
    assert!(distance(bone(&last, 5), bone(&next, 5)) < 0.2);
    let before = a.weight();
    let tail = a.sample(frame(Mode::Inactive, 0.), &r);
    assert!(a.weight() < before && !tail.is_empty());
    for _ in 0..20 {
        a.sample(frame(Mode::Inactive, 0.), &r);
    }
    assert_eq!(a.weight(), 0.);
    assert!(a.sample(frame(Mode::Inactive, 0.), &r).is_empty());
}
#[test]
fn blendout_tracks_live_native_pose_not_a_cached_idle() {
    let (n, pa, mut r) = rig();
    let mut a = Animator::bind(&n, &pa, &r).unwrap();
    for _ in 0..15 {
        a.sample(frame(Mode::Climb, 0.5), &r);
    }
    r[5].rot = [0., 0.2_f32.sin(), 0., 0.2_f32.cos()];
    r[5].pos = [3., 4., 5.];
    let mut f = frame(Mode::Inactive, 0.);
    f.dt = 0.1;
    a.sample(f, &r);
    f.dt = 0.07;
    let tail = a.sample(f, &r);
    assert!(distance(bone(&tail, 5), &r[5]) < 0.001);
    assert_eq!(bone(&tail, 5).pos, r[5].pos);
    a.reset();
    assert!(a.sample(frame(Mode::Inactive, 0.), &r).is_empty());
}
#[test]
fn malformed_input_fails_closed_and_extremes_are_bounded() {
    let (n, pa, r) = rig();
    let mut a = Animator::bind(&n, &pa, &r).unwrap();
    for f in [
        Frame {
            dt: f32::NAN,
            ..frame(Mode::Vault, 0.)
        },
        Frame {
            dt: -1.,
            ..frame(Mode::Vault, 0.)
        },
        Frame {
            progress: f32::INFINITY,
            ..frame(Mode::Vault, 0.)
        },
        Frame {
            ledge_height: f32::NAN,
            ..frame(Mode::Vault, 0.)
        },
    ] {
        assert!(a.sample(f, &r).is_empty());
        assert_eq!(a.weight(), 0.);
    }
    assert!(a.sample(frame(Mode::Slide, 0.), &r[..2]).is_empty());
    let out = a.sample(
        Frame {
            dt: f32::MAX,
            progress: f32::MAX,
            ledge_height: f32::MAX,
            mode: Mode::Climb,
        },
        &r,
    );
    assert!(!out.is_empty());
    assert!(a.weight() < 1.);
    let mut bad = r.clone();
    bad[2].rot = [0.; 4];
    assert!(a.sample(frame(Mode::Climb, 0.), &bad).is_empty());
    let mut cycle = pa.clone();
    cycle[0] = 3;
    assert!(Animator::bind(&n, &cycle, &r).is_err());
    assert!(Animator::bind(&n, &pa[..2], &r).is_err());
}
#[test]
fn native_nonaccum_hip_alias_requires_anatomical_topology() {
    let (mut n, mut pa, r) = rig();
    n[1] = "Bip01 NonAccum".to_owned();
    let a = Animator::bind(&n, &pa, &r).unwrap();
    assert!(a.bound_indices().contains(&1));
    pa[11] = 0;
    let a = Animator::bind(&n, &pa, &r).unwrap();
    assert!(!a.bound_indices().contains(&1));
}

#[test]
fn arbitrary_order_and_missing_segments_are_supported_without_guessing_axes() {
    let (mut n, mut pa, mut r) = rig();
    // A parent after its child is legal in the SDK arrays.
    n.swap(1, 3);
    r.swap(1, 3);
    pa.swap(1, 3);
    for p in &mut pa {
        *p = match *p {
            1 => 3,
            3 => 1,
            v => v,
        };
    }
    let mut a = Animator::bind(&n, &pa, &r).unwrap();
    assert!(!a.sample(frame(Mode::Climb, 0.5), &r).is_empty());
    n[6] = "Unknown Forearm".to_owned();
    let a = Animator::bind(&n, &pa, &r).unwrap();
    assert!(!a.bound_indices().contains(&5));
}

#[test]
fn degenerate_anatomy_keeps_valid_role_bindings() {
    let (names, parents, mut rest) = rig();
    // Missing up (the original fixture), then a collinear right/up pair.
    for height in [0., 20.] {
        rest[4].pos = [0., 0., height];
        rest[11].pos = [0., 0., -1.];
        rest[14].pos = [0., 0., 1.];
        let mut animator = Animator::bind(&names, &parents, &rest).unwrap();
        assert_eq!(animator.bound_indices().len(), 15);
        let output = animator.sample(frame(Mode::Vault, 0.3), &rest);
        assert_eq!(output.len(), 15);
        for (_, pose) in output {
            assert!(pose.rot.iter().all(|v| v.is_finite()));
            assert!((pose.rot.iter().map(|v| v * v).sum::<f32>() - 1.).abs() < 1e-5);
        }
    }
}

#[test]
fn anatomical_body_frame_is_equivariant_to_rig_root_orientation() {
    let (names, parents, mut rest) = rig();
    rest[0].rot = [0., 0., 0., 1.];
    // Nondegenerate anatomy, with asymmetric shoulder height to exercise projection.
    rest[2].pos = [0., 0., 12.];
    rest[3].pos = [0., 0., 15.];
    rest[4].pos = [0., 0., 18.];
    rest[5].pos = [-16., 0., 5.];
    rest[8].pos = [16., 0., 6.];
    rest[11].pos = [-8., 0., 0.];
    rest[14].pos = [8., 0., 0.];
    for (pivot, hip_width, rotation) in [
        (0, 8., [0.5, 0.5, 0.5, 0.5]),
        (0, 8., [0., 0., 0.38268343, 0.9238795]),
        (0, 8., [1., 0., 0., 0.]),
        // Anatomy can be rotated below an identity scene root, too.
        (1, 8., [0.5, 0.5, 0.5, 0.5]),
        // Coincident thighs must fall back to the shoulder pair, not scene axes.
        (1, 0., [0.5, 0.5, 0.5, 0.5]),
    ] {
        rest[11].pos[0] = -hip_width;
        rest[14].pos[0] = hip_width;
        let mut rotated = rest.clone();
        rotated[pivot].rot = rotation;
        let mut a = Animator::bind(&names, &parents, &rest).unwrap();
        let mut b = Animator::bind(&names, &parents, &rotated).unwrap();
        for mode in [
            Mode::Vault,
            Mode::LedgeGrab,
            Mode::Climb,
            Mode::Slide,
            Mode::Inactive,
        ] {
            for step in 0..61 {
                let original = a.sample(frame(mode, step as f32 / 60.), &rest);
                let transformed = b.sample(frame(mode, step as f32 / 60.), &rotated);
                assert_eq!(original.len(), transformed.len());
                for ((i, p), (j, q)) in original.iter().zip(&transformed) {
                    assert_eq!(i, j);
                    let mut expected = *p;
                    if *i == pivot as u32 {
                        expected.rot = multiply(rotation, p.rot);
                    }
                    assert!(
                        distance(&expected, q) < 1e-6,
                        "pivot {pivot} {mode:?} step {step} joint {i}"
                    );
                    assert_eq!(p.pos, q.pos);
                }
            }
        }
    }
}
