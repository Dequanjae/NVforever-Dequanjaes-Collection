use nvforever_delirium::{
    agent_controller::{ContactInput, Controller, FrameInput, FrameOutput, HitInput, Phase},
    controller::BodyInput,
};
use std::sync::{Arc, Barrier};

// Immutable upstream slots cannot reset; each scenario starts in a fresh process.
fn child(name: &str) -> bool {
    if std::env::var("NVF_MULTI_AGENT_CHILD").as_deref() == Ok(name) {
        return true;
    }
    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", name, "--nocapture"])
        .env("NVF_MULTI_AGENT_CHILD", name)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    false
}

fn humanoid(x: f32) -> Vec<BodyInput> {
    let parts = [
        ("Pelvis", -1, [0., 0., 1.]),
        ("L Thigh", 0, [-0.12, 0., 0.78]),
        ("L Calf", 1, [-0.12, 0., 0.43]),
        ("L Foot", 2, [-0.12, -0.08, 0.08]),
        ("R Thigh", 0, [0.12, 0., 0.78]),
        ("R Calf", 4, [0.12, 0., 0.43]),
        ("R Foot", 5, [0.12, -0.08, 0.08]),
        ("Spine", 0, [0., 0., 1.15]),
        ("Spine1", 7, [0., 0., 1.36]),
        ("Head", 8, [0., 0., 1.72]),
        ("L Clavicle", 8, [-0.15, 0., 1.45]),
        ("L UpperArm", 10, [-0.34, 0., 1.38]),
        ("L Forearm", 11, [-0.52, 0., 1.2]),
        ("L Hand", 12, [-0.64, 0., 1.02]),
        ("R Clavicle", 8, [0.15, 0., 1.45]),
        ("R UpperArm", 14, [0.34, 0., 1.38]),
        ("R Forearm", 15, [0.52, 0., 1.2]),
        ("R Hand", 16, [0.64, 0., 1.02]),
    ];
    parts
        .into_iter()
        .enumerate()
        .map(|(i, (name, parent, mut pos))| {
            pos[0] += x;
            BodyInput {
                name: format!("Bip01 {name}"),
                parent,
                mass: if i == 0 { 12. } else { 3. },
                pos,
                rot: [0., 0., 0., 1.],
                lin_vel: [0.; 3],
                ang_vel: [0.; 3],
            }
        })
        .collect()
}
fn support(b: &[BodyInput]) -> Vec<ContactInput> {
    [3, 6]
        .map(|i| ContactInput {
            body: i as u16,
            point: [b[i].pos[0], b[i].pos[1], b[i].pos[2] - 0.08],
            normal: [0., 0., 1.],
            impulse: 1.,
        })
        .to_vec()
}
fn frame<'a>(b: &'a [BodyInput], contacts: &'a [ContactInput]) -> FrameInput<'a> {
    FrameInput {
        bodies: b,
        contacts,
        hit: None,
        dt: 1. / 60.,
        dead: false,
        suspended: false,
        grounded: true,
    }
}
fn hit(b: &[BodyInput], speed: f32) -> HitInput {
    HitInput {
        point: b[13].pos,
        direction: [1., 0., 0.],
        delta_velocity: speed,
        body_part: 13,
    }
}
fn signature(out: &FrameOutput) -> Vec<[f32; 3]> {
    out.joints
        .iter()
        .map(|j| j.torque)
        .chain(out.forces.iter().flat_map(|f| [f.force, f.torque]))
        .collect()
}

#[test]
fn independent_lifetimes_and_compatible_definition() {
    if !child("independent_lifetimes_and_compatible_definition") {
        return;
    }
    let a = humanoid(0.);
    let b = humanoid(10.);
    assert_eq!(a.len(), 18);
    let ac = support(&a);
    let bc = support(&b);
    let mut first = Controller::new(&a).unwrap();
    let mut second = Controller::new(&b).expect("a second compatible real Agent must coexist");
    let mut f = frame(&a, &ac);
    f.hit = Some(hit(&a, 0.5));
    let out = first.step(f).unwrap();
    assert_eq!(out.phase, Phase::Reacting);
    assert!(out.active);
    assert!(signature(&out).iter().flatten().any(|v| *v != 0.));
    assert_eq!(second.step(frame(&b, &bc)).unwrap().phase, Phase::Balancing);
    let mut f = frame(&b, &bc);
    f.hit = Some(hit(&b, 3.5));
    assert_eq!(second.step(f).unwrap().phase, Phase::Falling);
    assert_eq!(first.step(frame(&a, &ac)).unwrap().phase, Phase::Reacting);
    let mut f = frame(&a, &ac);
    f.dead = true;
    assert_eq!(first.step(f).unwrap().phase, Phase::Dead);
    assert_eq!(second.step(frame(&b, &bc)).unwrap().phase, Phase::Falling);
    drop(first);
    let mut first = Controller::new(&a).unwrap();
    assert_eq!(first.step(frame(&a, &ac)).unwrap().phase, Phase::Balancing);
    assert_eq!(second.step(frame(&b, &bc)).unwrap().phase, Phase::Falling);
    let mut changed = a.clone();
    changed[1].pos[0] -= 1.;
    let error = Controller::new(&changed)
        .err()
        .expect("incompatible geometry must fail");
    assert!(error.contains("geometry"), "{error}");
    changed = a.clone();
    changed[1].mass += 1.;
    assert!(Controller::new(&changed).is_err());
    // Failed creation must not invalidate either existing lifetime.
    assert_eq!(first.step(frame(&a, &ac)).unwrap().phase, Phase::Balancing);
    assert_eq!(second.step(frame(&b, &bc)).unwrap().phase, Phase::Falling);
}

#[test]
fn concurrent_construction_and_steps_match_isolated_agent() {
    if !child("concurrent_construction_and_steps_match_isolated_agent") {
        return;
    }
    let barrier = Arc::new(Barrier::new(2));
    let workers: Vec<_> = (0..2)
        .map(|_| {
            let barrier = barrier.clone();
            std::thread::spawn(move || {
                let b = humanoid(0.);
                let c = support(&b);
                barrier.wait();
                let controller = Controller::new(&b);
                // Keep successful construction alive until both attempts finish.
                barrier.wait();
                let mut ctl = controller.expect("concurrent compatible construction");
                let mut outputs = Vec::new();
                for tick in 0..12 {
                    let mut f = frame(&b, &c);
                    if tick == 0 {
                        f.hit = Some(hit(&b, 0.5));
                    }
                    outputs.push(signature(&ctl.step(f).unwrap()));
                }
                outputs
            })
        })
        .collect();
    let outputs: Vec<_> = workers.into_iter().map(|t| t.join().unwrap()).collect();
    assert_eq!(outputs[0], outputs[1]);
    let b = humanoid(0.);
    let c = support(&b);
    let mut isolated = Controller::new(&b).unwrap();
    for tick in 0..12 {
        let mut f = frame(&b, &c);
        if tick == 0 {
            f.hit = Some(hit(&b, 0.5));
        }
        assert_eq!(
            outputs[0][tick],
            signature(&isolated.step(f).unwrap()),
            "tick {tick}"
        );
    }
}
