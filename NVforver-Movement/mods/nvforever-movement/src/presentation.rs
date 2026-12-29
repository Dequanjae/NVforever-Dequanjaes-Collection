// SPDX-License-Identifier: GPL-3.0-only
//! Native configuration and native-body pose adapter, motion-instance state only.
use crate::{animation, controller, settings::Settings};
use nvforever_codemod::v04;
use nvforever_codemod::{config, log, types};
use std::sync::{LazyLock, Mutex};

pub fn settings() -> Settings {
    let d = Settings::default();
    let get = |key: &str, fallback: f32| config::get_float(key).map_or(fallback, |v| v as f32);
    Settings {
        ground_friction: get("ground_friction", d.ground_friction),
        stop_speed: get("stop_speed", d.stop_speed),
        ground_acceleration: get("ground_acceleration", d.ground_acceleration),
        air_acceleration: get("air_acceleration", d.air_acceleration),
        air_speed_limit: get("air_speed_limit", d.air_speed_limit),
        max_speed: get("max_speed", d.max_speed),
        slide_friction: get("slide_friction", d.slide_friction),
        slide_duration: get("slide_duration", d.slide_duration),
    }
    .sanitized()
}
pub fn describe() -> String {
    format!("{:?}", settings())
}
fn info(s: &str) {
    log::write(log::Level::Info, &format!("VM {s}"));
}
fn local(p: &v04::BonePose) -> animation::BonePose {
    animation::BonePose {
        rot: [p.rot.x, p.rot.y, p.rot.z, p.rot.w],
        pos: [p.pos.x, p.pos.y, p.pos.z],
    }
}
struct Body {
    skeleton: u32,
    animator: Option<animation::Animator>,
    request: animation::Frame,
    logged_mode: animation::Mode,
    log_time: f32,
}
static BODY: LazyLock<Mutex<Body>> = LazyLock::new(|| {
    Mutex::new(Body {
        skeleton: 0,
        animator: None,
        request: animation::Frame {
            mode: animation::Mode::Inactive,
            progress: 0.,
            dt: 0.,
            ledge_height: 0.,
        },
        logged_mode: animation::Mode::Inactive,
        log_time: 0.,
    })
});
pub fn clear() {
    let mut body = BODY.lock().unwrap();
    if let Some(a) = body.animator.as_mut() {
        a.reset();
    }
    body.request.mode = animation::Mode::Inactive;
    body.logged_mode = animation::Mode::Inactive;
}
pub fn prepare(
    frame: &v04::ActorFrameIn,
    c: &controller::Controller,
    native: bool,
    reset: bool,
    dt: f32,
    tune: Settings,
) {
    let mut body = BODY.lock().unwrap();
    if let Some(s) = &frame.skeleton {
        let rest: Vec<_> = s.rest.iter().map(local).collect();
        body.animator = match animation::Animator::bind(&s.names, &s.parents, &rest) {
            Ok(a) => {
                info(&format!(
                    "body animation bound skeleton={} bones={}",
                    frame.skeleton_id,
                    s.names.len()
                ));
                Some(a)
            }
            Err(e) => {
                info(&format!("body animation binding refused {e}"));
                None
            }
        };
        body.skeleton = frame.skeleton_id;
    } else if body.skeleton != frame.skeleton_id {
        body.animator = None;
        body.skeleton = frame.skeleton_id;
    }
    if reset || native {
        if let Some(a) = body.animator.as_mut() {
            a.reset();
        }
    }
    let mode = if native {
        animation::Mode::Inactive
    } else {
        match c.mode {
            controller::Mode::Vault => animation::Mode::Vault,
            controller::Mode::LedgeGrab => animation::Mode::LedgeGrab,
            controller::Mode::Climb => animation::Mode::Climb,
            controller::Mode::Slide => animation::Mode::Slide,
            _ => animation::Mode::Inactive,
        }
    };
    let progress = match mode {
        animation::Mode::Vault | animation::Mode::Climb => {
            (c.stage as f32 / 3. + (c.timer * 0.5).min(0.30)).clamp(0., 1.)
        }
        animation::Mode::Slide => (c.timer / tune.slide_duration).clamp(0., 1.),
        animation::Mode::LedgeGrab => (c.timer / 0.3).clamp(0., 1.),
        _ => 0.,
    };
    body.request = animation::Frame {
        mode,
        progress,
        dt,
        ledge_height: (c.target.2 - frame.root.pos.z).clamp(0., 160.),
    };
}
pub fn finalize(dt: f32, posts: &[v04::ActorPost]) -> Vec<v04::PoseOut> {
    let mut body = BODY.lock().unwrap();
    let mut out = Vec::new();
    let request = animation::Frame { dt, ..body.request };
    body.log_time += if dt.is_finite() {
        dt.clamp(0., 0.25)
    } else {
        0.
    };
    for post in posts.iter().filter(|p| p.actor == 0x14).take(1) {
        if post.skeleton_id != body.skeleton {
            continue;
        }
        let Some(vanilla) = &post.vanilla_pose else {
            continue;
        };
        let native: Vec<_> = vanilla.iter().map(local).collect();
        let Some(animator) = body.animator.as_mut() else {
            continue;
        };
        let edits = animator.sample(request, &native);
        if edits.is_empty() {
            continue;
        }
        let mut pose = vanilla.clone();
        let mut indices = Vec::with_capacity(edits.len());
        let mut change = 0.0f32;
        for (i, p) in edits {
            let Some(dst) = pose.get_mut(i as usize) else {
                continue;
            };
            let old = [dst.rot.x, dst.rot.y, dst.rot.z, dst.rot.w];
            change = change.max(
                old.iter()
                    .zip(p.rot)
                    .map(|(a, b)| (a - b).abs())
                    .fold(0., f32::max),
            );
            dst.rot = types::Quat {
                x: p.rot[0],
                y: p.rot[1],
                z: p.rot[2],
                w: p.rot[3],
            };
            dst.pos = types::Vec3 {
                x: p.pos[0],
                y: p.pos[1],
                z: p.pos[2],
            };
            indices.push(i);
        }
        if body.logged_mode != request.mode || body.log_time >= 0.15 {
            info(&format!(
                "body animation mode={:?} phase={:.3} joints={} max-quat-delta={:.4}",
                request.mode,
                request.progress,
                indices.len(),
                change
            ));
            body.logged_mode = request.mode;
            body.log_time = 0.;
        }
        out.push(v04::PoseOut::masked(post.actor, pose, indices));
    }
    out
}
