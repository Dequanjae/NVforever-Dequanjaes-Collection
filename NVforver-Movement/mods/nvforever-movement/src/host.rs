// SPDX-License-Identifier: GPL-3.0-only
use crate::controller::{analog_wish, Controller, Input, Ledge, World, V};
use crate::presentation;
use nvforever_codemod::v02::{mod_scope, modifier_types, physics_movement};
use nvforever_codemod::v04::{
    self, anim_assets, motion_types, movement_control, pose_control, CodeModV04,
};
use nvforever_codemod::{
    actors, events, game_time, log, refs, script, types, CallCtx, Event, Value,
};
use std::sync::Mutex;
const PLAYER: u32 = 0x14;
const CACHE: &str = "movement-status.txt";
const CONTROL: &str = "movement-control.bin";
const AIR_LAYER: &str = "movement-air";
struct Runtime {
    wanted: bool,
    pose: Option<u64>,
    movement: Option<u64>,
    enable: u32,
    disable: u32,
    status: u32,
    reason: String,
    epoch: u64,
}
static RUNTIME: Mutex<Runtime> = Mutex::new(Runtime {
    wanted: true,
    pose: None,
    movement: None,
    enable: 0,
    disable: 0,
    status: 0,
    reason: String::new(),
    epoch: 0,
});
static MOTION_EPOCH: Mutex<u64> = Mutex::new(0);
static RESET_NEXT: Mutex<bool> = Mutex::new(true);
static TELEMETRY: Mutex<f32> = Mutex::new(0.);
fn info(s: &str) {
    log::write(log::Level::Info, &format!("VM {s}"));
}
fn v(v: types::Vec3) -> V {
    V(v.x, v.y, v.z)
}
fn vec(v: V) -> types::Vec3 {
    types::Vec3 {
        x: v.0,
        y: v.1,
        z: v.2,
    }
}
fn err(e: types::Error) -> String {
    e.message
}
fn query_error(e: types::Error) -> String {
    info(&format!(
        "collision query failed code={:?} message={}",
        e.code, e.message
    ));
    e.message
}
struct Collision;
impl World for Collision {
    fn clear(&mut self, from: V, to: V) -> Result<bool, String> {
        // Host sweep accepts feet, not centres; it adds height/2 internally.
        // shortcut: conservative standing capsule, not the native cone; reject marginal fits.
        let to = if (to - from).len() < 0.001 {
            to + V(0., 0., 0.01)
        } else {
            to
        };
        physics_movement::sweep_capsule(vec(from), vec(to), 24., 132.)
            .map(|h| {
                if let Some(ref hit) = h {
                    info(&format!(
                        "clearance blocked distance={:.3} normal={:?} from={from:?} to={to:?}",
                        hit.distance, hit.normal
                    ));
                }
                h.is_none()
            })
            .map_err(query_error)
    }
    fn ledge(&mut self, origin: V, forward: V) -> Result<Option<Ledge>, String> {
        physics_movement::find_ledge(vec(origin), vec(forward), 150., 100.)
            .map(|h| {
                info(&format!("ledge probe origin={origin:?} hit={h:?}"));
                h.map(|h| Ledge {
                    target: v(h.target_point),
                    height: h.ledge_height,
                })
            })
            .map_err(query_error)
    }
    fn supported(&mut self, at: V) -> Result<bool, String> {
        physics_movement::sweep_capsule(
            vec(at + V(0., 0., 2.)),
            vec(at - V(0., 0., 10.)),
            24.,
            132.,
        )
        .map(|h| h.is_some_and(|h| h.normal.z >= 0.7))
        .map_err(query_error)
    }
}
fn control(r: &mut Runtime, active: bool) -> Result<(), String> {
    r.epoch = r.epoch.wrapping_add(1).max(1);
    publish_control(r, active)
}
fn publish_control(r: &Runtime, active: bool) -> Result<(), String> {
    let mut b = r.epoch.to_le_bytes().to_vec();
    b.push(active as u8);
    // Stance is Airborne while hanging; sample native Sneak in gameplay, not raw keys.
    b.push((active && number("IsSneaking", Some(PLAYER))? != 0.) as u8);
    b.extend(game_time::frame().to_le_bytes());
    // Cache is an explicit cross-instance channel; Rust statics are not shared between tiers.
    anim_assets::write_cache_file(CONTROL, &b).map_err(err)
}
fn release(r: &mut Runtime, reason: &str) -> Result<(), String> {
    let mut errors = Vec::new();
    if r.movement.is_some() || r.pose.is_some() || r.reason != reason {
        if let Err(e) = control(r, false) {
            errors.push(e);
        }
    }
    if let Some(token) = r.movement.take() {
        if let Err(e) = movement_control::release_movement(v04::MovementClaim { token }) {
            if e.code != types::ErrorCode::NotFound {
                r.movement = Some(token);
                errors.push(e.message);
            }
        }
    }
    if let Some(token) = r.pose.take() {
        if let Err(e) = pose_control::release_pose(v04::PoseClaim { token }) {
            if e.code != types::ErrorCode::NotFound {
                r.pose = Some(token);
                errors.push(e.message);
            }
        }
    }
    if let Err(e) = mod_scope::clear_layer(AIR_LAYER) {
        errors.push(e.message);
    }
    if errors.is_empty() {
        if r.reason != reason {
            info(&format!("claims released reason={reason}"));
            r.reason = reason.into();
        }
        Ok(())
    } else {
        Err(errors.join("; "))
    }
}
fn claim(r: &mut Runtime) -> Result<(), String> {
    if r.movement.is_some() {
        return Ok(());
    }
    let pose = pose_control::claim_pose(
        PLAYER,
        &v04::ClaimSpec {
            bones: v04::ClaimBones::LowerBody,
            extra: [
                "Bip01 Spine",
                "Bip01 Spine1",
                "Bip01 L UpperArm",
                "Bip01 R UpperArm",
                "Bip01 L Forearm",
                "Bip01 R Forearm",
                "Bip01 L Hand",
                "Bip01 R Hand",
            ]
            .iter()
            .map(|s| s.to_string())
            .collect(),
            priority: 40,
            vanilla_as_input: true,
        },
    )
    .map_err(err)?;
    r.pose = Some(pose.token);
    let movement =
        match movement_control::claim_movement(PLAYER, v04::RootMotionMode::ModDisplacement) {
            Ok(c) => c,
            Err(e) => {
                let _ = release(r, "claim-failed");
                return Err(e.message);
            }
        };
    r.movement = Some(movement.token);
    let spec = modifier_types::LayerSpec {
        name: AIR_LAYER.into(),
        priority: 40,
        weight: 1.,
        mode: modifier_types::BlendMode::Override,
    };
    if let Err(e) = physics_movement::set_air_control(&spec, 0.) {
        let _ = release(r, "air-layer-failed");
        return Err(e.message);
    }
    if let Err(e) = control(r, true) {
        let _ = release(r, "control-channel-failed");
        return Err(e);
    }
    r.reason = "active".into();
    info(&format!(
        "claims acquired actor=00000014 pose={} movement={} mode=mod-displacement",
        pose.token, movement.token
    ));
    Ok(())
}
fn number(name: &str, on: Option<u32>) -> Result<f64, String> {
    script::call(name, on, &[])
        .map_err(err)?
        .as_number()
        .filter(|x| x.is_finite())
        .ok_or_else(|| format!("invalid safety query {name}"))
}
fn guard() -> Result<Option<&'static str>, String> {
    if game_time::in_menu_mode() {
        return Ok(Some("menu"));
    }
    if actors::is_dead(PLAYER) {
        return Ok(Some("dead"));
    }
    for (verb, reason, on) in [
        ("GetKnockedState", "knocked", Some(PLAYER)),
        ("GetSitting", "furniture", Some(PLAYER)),
        ("GetSleeping", "sleeping", Some(PLAYER)),
        ("GetRestrained", "restrained", Some(PLAYER)),
        ("GetVATSMode", "vats", None),
        ("GetPlayerControlsDisabled", "controls-disabled", None),
    ] {
        if number(verb, on)? != 0. {
            return Ok(Some(reason));
        }
    }
    Ok(None)
}
fn status(r: &Runtime) -> String {
    let pos = refs::position(PLAYER).map(v);
    let vel = physics_movement::get_velocity(PLAYER).map(v);
    let telemetry = anim_assets::read_cache_file(CACHE)
        .ok()
        .flatten()
        .and_then(|b| String::from_utf8(b).ok())
        .unwrap_or_else(|| "state=not-yet-observed".into());
    format!("wanted={} claimed={} reason={} position={:?} velocity={:?} speed={:.2} last-observation=[{}]",r.wanted,r.movement.is_some(),r.reason,pos,vel,vel.as_ref().map_or(0.,|v|v.flat().len()),telemetry)
}
struct Movement;
impl CodeModV04 for Movement {
    fn init() -> Result<(), String> {
        if motion_types::in_motion_tier() {
            return Ok(());
        }
        info(&format!(
            "native tuning loaded {}",
            presentation::describe()
        ));
        let mut r = RUNTIME.lock().unwrap();
        r.enable = script::register("VM_Enable", &[], script::ParamType::Int).map_err(err)?;
        r.disable = script::register("VM_Disable", &[], script::ParamType::Int).map_err(err)?;
        r.status = script::register("VM_Status", &[], script::ParamType::Text).map_err(err)?;
        for kind in [
            events::Kind::Tick,
            events::Kind::GameLoaded,
            events::Kind::NewGame,
            events::Kind::Death,
        ] {
            events::subscribe(events::Filter {
                kind,
                subject: None,
                form: None,
            })
            .map_err(err)?;
        }
        r.reason = "waiting-for-safe-gameplay".into();
        control(&mut r, false)?;
        // Cache is diagnostics only, never read as controller state or authority.
        anim_assets::write_cache_file(
            CACHE,
            b"state=waiting-for-safe-gameplay (no motion observed this session)",
        )
        .map_err(err)?;
        info("ready autoactive after Code Mods enable; native Jump vault/grab, Jump again climb, Sneak drop/slide; VM_Disable / VM_Enable / VM_Status; crouch collider requires host sneak-bounding-box");
        Ok(())
    }
    fn call_function(id: u32, _args: &[Value], _ctx: &CallCtx) -> Result<Value, String> {
        let mut r = RUNTIME.lock().unwrap();
        if id == r.status {
            let s = status(&r);
            info(&format!("status {s} settings={}", presentation::describe()));
            return Ok(Value::Text(s));
        }
        if id == r.disable {
            r.wanted = false;
            release(&mut r, "disabled")?;
            return Ok(Value::Int(0));
        }
        if id == r.enable {
            r.wanted = true;
            if let Some(reason) = guard()? {
                release(&mut r, reason)?;
            } else {
                claim(&mut r)?;
            }
            info("enabled requested (claims resume when gameplay is safe)");
            return Ok(Value::Int(1));
        }
        Err("unknown VM function".into())
    }
    fn on_event(event: Event) {
        let mut r = RUNTIME.lock().unwrap();
        let result = match event {
            Event::GameLoaded | Event::NewGame => {
                r.wanted = true;
                release(&mut r, "session-reset")
            }
            Event::Death(e) if e.actor == PLAYER => release(&mut r, "dead"),
            Event::Tick(_) if r.wanted => match guard() {
                Ok(Some(reason)) => release(&mut r, reason),
                Ok(None) => claim(&mut r).and_then(|_| publish_control(&r, true)),
                Err(e) => {
                    let _ = release(&mut r, "safety-query-failed");
                    Err(e)
                }
            },
            Event::Tick(_) if r.movement.is_some() || r.pose.is_some() => {
                release(&mut r, "cleanup-retry")
            }
            _ => Ok(()),
        };
        if let Err(e) = result {
            info(&format!("error {e}"));
            r.wanted = false;
        }
    }
    fn on_motion_prepare(dt: f32, frames: Vec<v04::ActorFrameIn>) -> Vec<v04::MotionOut> {
        let tune = presentation::settings();
        static LAST_TUNING: Mutex<Option<crate::settings::Settings>> = Mutex::new(None);
        let mut applied = LAST_TUNING.lock().unwrap();
        if *applied != Some(tune) {
            info(&format!("motion tuning applied {tune:?}"));
            *applied = Some(tune);
        }
        drop(applied);
        let mut result = Vec::with_capacity(1);
        let control = anim_assets::read_cache_file(CONTROL).ok().flatten();
        let Some(control) = control.filter(|b| {
            b.len() == 18
                && b[8] == 1
                && b[9] <= 1
                && game_time::frame()
                    .checked_sub(u64::from_le_bytes(b[10..18].try_into().unwrap()))
                    .is_some_and(|age| age <= 120)
        }) else {
            *RESET_NEXT.lock().unwrap() = true;
            presentation::clear();
            return result;
        };
        let epoch = u64::from_le_bytes(control[..8].try_into().unwrap());
        let mut last = MOTION_EPOCH.lock().unwrap();
        let reset = std::mem::take(&mut *RESET_NEXT.lock().unwrap()) || *last != epoch;
        *last = epoch;
        for frame in frames.into_iter().filter(|f| f.actor == PLAYER).take(1) {
            let mut c = if reset || frame.skeleton.is_some() {
                Controller::default()
            } else {
                Controller::decode(&frame.state)
            };
            let before = c.mode;
            let unsafe_frame = game_time::in_menu_mode()
                || frame.flags.intersects(
                    v04::FrameFlags::SUSPENDED | v04::FrameFlags::DEAD | v04::FrameFlags::RAGDOLLED,
                )
                || matches!(frame.intent.stance, v04::Stance::Swim);
            let i = Input {
                pos: v(frame.root.pos),
                velocity: v(frame.velocity),
                wish: analog_wish(
                    v(frame.intent.desired_velocity),
                    frame.intent.analog.map(|a| (a.push, a.full_speed)),
                ),
                yaw: frame.root.yaw,
                grounded: frame.ground.grounded,
                crouch: control[9] == 1 || matches!(frame.intent.stance, v04::Stance::Sneak),
                jump: frame.intent.actions.contains(v04::ActionFlags::JUMP),
                suspended: unsafe_frame,
            };
            let mut out = c.step_tuned(dt, i, &mut Collision, tune);
            presentation::prepare(&frame, &c, out.native || unsafe_frame, reset, dt, tune);
            if out.air_impulse.len() > 0.001 && !out.native {
                // XY impulse only: never replay an old vertical speed over native gravity/jump.
                if let Err(e) = physics_movement::add_impulse(PLAYER, vec(out.air_impulse)) {
                    info(&format!("air impulse refused {}", e.message));
                    out.native = true;
                }
            }
            let mut elapsed = TELEMETRY.lock().unwrap();
            *elapsed += dt.max(0.);
            if before != c.mode || !out.event.is_empty() || *elapsed >= 1. {
                let s=format!("frame={} state={} previous={} event={} pos={:.2},{:.2},{:.2} speed={:.2} grounded={} pass={} native={} stage={} timer={:.3} jump={} sneak={} wish={:.2} input-age={}",
                    game_time::frame(),c.mode.name(),before.name(),out.event,i.pos.0,i.pos.1,i.pos.2,i.velocity.flat().len(),i.grounded,out.pass,out.native,c.stage,c.timer,i.jump,i.crouch,i.wish.len(),game_time::frame().saturating_sub(u64::from_le_bytes(control[10..18].try_into().unwrap())));
                info(&s);
                if let Err(e) = anim_assets::write_cache_file(CACHE, s.as_bytes()) {
                    info(&format!("diagnostic cache error {}", e.message));
                }
                *elapsed = 0.;
            }
            // Empty output means native motion, not a zero-displacement ownership override.
            if out.native {
                *RESET_NEXT.lock().unwrap() = true;
                continue;
            }
            result.push(v04::MotionOut {
                actor: PLAYER,
                state: c.encode(),
                displacement: vec(out.displacement),
                facing: None,
                pass_through: out.pass,
                view: (out.view_drop != 0. || out.view_roll != 0.).then_some(v04::ViewOffset {
                    drop: out.view_drop,
                    roll: out.view_roll,
                }),
            });
        }
        result
    }
    fn on_config_changed(key: &str) {
        info(&format!(
            "settings changed key={key} {}",
            presentation::describe()
        ));
    }
    fn on_pose_finalize(dt: f32, posts: Vec<v04::ActorPost>) -> Vec<v04::PoseOut> {
        let posed = presentation::finalize(dt, &posts);
        static POST_TIME: Mutex<f32> = Mutex::new(0.0);
        let mut elapsed = POST_TIME.lock().unwrap();
        *elapsed += if dt.is_finite() {
            dt.clamp(0.0, 0.25)
        } else {
            0.0
        };
        if *elapsed >= 0.25 {
            for post in posts.into_iter().filter(|p| p.actor == PLAYER).take(1) {
                let d = post.actual_displacement;
                let p = post.root.pos;
                info(&format!("actual frame={} displacement={:.3},{:.3},{:.3} pos={:.2},{:.2},{:.2} grounded={}",
                    game_time::frame(), d.x, d.y, d.z, p.x, p.y, p.z, post.ground.grounded));
            }
            *elapsed = 0.0;
        }
        posed
    }
    fn on_shutdown() {
        if !motion_types::in_motion_tier() {
            let mut r = RUNTIME.lock().unwrap();
            r.wanted = false;
            // The host forbids movement/pose release here and retires both scopes after this callback.
            // Explicit VM_Disable and safety handoffs still release immediately in the gameplay tier.
            r.movement = None;
            r.pose = None;
            info("shutdown; host retires scoped movement/pose claims and modifier layers");
        }
    }
}
nvforever_codemod::export_codemod_v04!(Movement);
