//! Stock NVForever owns physics. Delirium supplies bounded positional motor goals.
use std::sync::Mutex;
use nvforever_codemod::{export_codemod_v04, actors, events, forms, refs, log, script, types, CallCtx, Event, Value};
use nvforever_codemod::v02::spatial_query;
use nvforever_codemod::v04::{
    anim_assets, motion_types, physical_rig, pose_control, ActorFrameIn, ActorPost,
    AnimEvent, BodyMode, ClaimBones, ClaimSpec, CodeModV04, FrameFlags, MotionOut,
    MotorTarget, PoseOut, SkeletonInfo,
};
use crate::{actuation, recovery};
use crate::controller::BodyInput;
use crate::agent_controller::{Controller, ContactInput, FrameInput, FrameOutput, HitInput, Phase};

const UNITS: f32 = actuation::UNITS;
const PLAYER: u32 = 0x14;
const SESSION: &[u8] = b"DV08";
const ROSTER: &str = "dv08-attachments.bin";
const MAX_ACTORS: usize = 4;
const DISCOVERY_RADIUS: f32 = 2100.0; // 30 metres in this host's game units.

struct Attached { actor: u32, pose: pose_control::PoseClaim, rig: physical_rig::Rig }
struct Gameplay { attach: u32, detach: u32, status: u32, auto: u32,
    automatic: bool, scan_elapsed: f32, selected: Vec<Attached> }
static GAME: Mutex<Gameplay> = Mutex::new(Gameplay { attach: 0, detach: 0, status: 0, auto: 0,
    automatic: true, scan_elapsed: 0.0, selected: Vec::new() });
static ASSETS: Mutex<Option<recovery::Assets>> = Mutex::new(None);

#[derive(Clone, Copy, PartialEq)]
enum Policy { Animation, Anchored, Dynamic, Limp }
struct Motion {
    actor: u32,
    count: usize,
    root: usize,
    controller: Controller,
    maps: [recovery::Mapping; 2],
    recovery_durations: [f32; 2],
    local_forward: [f32; 3],
    phase: Option<Phase>,
    policy: Option<Policy>,
    mode_wait: Option<f32>,

    clip: usize,
    progress: f32,
    recovery_logged: bool,
    failed: bool,
    elapsed: f32,
    next_diagnostic: f32,
    accumulated: f32,
    pending_hit: Option<HitInput>,
    sampled: Vec<BodyInput>,
    sampled_at: f32,
    motor_reported: bool,
}
struct MotionStore {
    owner: Option<(u32, u32)>, generation: Option<u64>, skeleton: Option<SkeletonInfo>,
    active: Option<Motion>, refused: bool,
}
static MOTION: Mutex<Vec<MotionStore>> = Mutex::new(Vec::new());
fn info(text: &str) { log::write(log::Level::Info, text); }
fn warn(text: &str) { log::write(log::Level::Warn, text); }
fn error(e: types::Error) -> String { e.message }
fn va(v: types::Vec3) -> [f32; 3] { [v.x, v.y, v.z] }
fn vec(v: [f32; 3]) -> types::Vec3 { types::Vec3 { x: v[0], y: v[1], z: v[2] } }
fn publish(game: &Gameplay) -> Result<(),String> {
    let records: Vec<_> = game.selected.iter().map(|a|(a.actor,a.rig.token)).collect();
    let data = crate::stock_feedback::encode(&records)?;
    anim_assets::write_cache_file(ROSTER,&data).map_err(error)
}

fn attach(game: &mut Gameplay, actor: u32) -> Result<(), String> {
    if actor == 0 || actor == PLAYER { return Err("Select a loaded humanoid NPC, not the player".into()); }
    if game.selected.iter().any(|a| a.actor == actor) { return Ok(()); }
    if game.selected.len() >= MAX_ACTORS { return Err("Nearby actor budget is full".into()); }
    let pose = pose_control::claim_pose(actor, &ClaimSpec {
        bones: ClaimBones::All, extra: Vec::new(), priority: 20, vanilla_as_input: true,
    }).map_err(error)?;
    let rig = match physical_rig::create_rig(actor) {
        Ok(rig) => rig,
        Err(e) => {
            if let Err(release) = pose_control::release_pose(pose) { warn(&format!("claim rollback failed: {}", release.message)); }
            return Err(e.message);
        }
    };
    game.selected.push(Attached { actor, pose, rig });
    if let Err(e) = publish(game) {
        let _ = detach_one(game,actor);
        return Err(format!("attachment publication failed: {e}"));
    }
    info(&format!("attached NPC {actor:08X}; Delirium initialization pending; owned={}",game.selected.len()));
    Ok(())
}
fn detach_one(game: &mut Gameplay, actor: u32) -> Result<(), String> {
    let Some(index) = game.selected.iter().position(|a| a.actor == actor) else { return Ok(()); };
    let a = game.selected.remove(index);
    if let Err(e) = publish(game) { game.selected.push(a); return Err(e); }
    // Try both releases even if one resource has already gone away after death.
    let retired = |result: Result<(), types::Error>| match result {
        Ok(()) => Ok(()),
        Err(e) if e.code == types::ErrorCode::NotFound => Ok(()),
        Err(e) => Err(e.message),
    };
    let rig = retired(physical_rig::destroy_rig(a.rig));
    let pose = retired(pose_control::release_pose(a.pose));
    match (rig, pose) {
        (Ok(()), Ok(())) => { info(&format!("released NPC {:08X} back to the engine", a.actor)); Ok(()) }
        (rig, pose) => {
            game.selected.push(a); // Retry unfinished retirement instead of losing owned handles.
            Err(format!("detach resource results: rig={rig:?}, pose={pose:?}"))
        }
    }
}
fn detach(game: &mut Gameplay) -> Result<(), String> {
    let actors: Vec<_> = game.selected.iter().map(|a| a.actor).collect();
    let mut errors = Vec::new();
    for actor in actors { if let Err(e) = detach_one(game,actor) { errors.push(e); } }
    if errors.is_empty() { Ok(()) } else { Err(errors.join("; ")) }
}
fn discover(game: &mut Gameplay) -> Result<(), String> {
    let origin = refs::position(PLAYER).map_err(error)?;
    let nearby = spatial_query::actors_in_radius(origin,DISCOVERY_RADIUS,64).map_err(error)?;
    let mut candidates = Vec::new();
    for actor in nearby {
        if actor == PLAYER || actor == 0 { continue; }
        let eligible = refs::is_3d_loaded(actor) && !refs::is_disabled(actor) && !actors::is_dead(actor)
            && refs::base(actor).ok().and_then(|base| forms::form_type(base).ok()).as_deref() == Some("NPC_");
        let distance = refs::distance(PLAYER,actor).map_err(error)?;
        candidates.push(crate::discovery::Candidate { actor, distance, eligible });
    }
    let current: Vec<_> = game.selected.iter().map(|a| a.actor).collect();
    let wanted = crate::discovery::select(&candidates,&current,PLAYER,DISCOVERY_RADIUS,MAX_ACTORS);
    for actor in current.iter().filter(|a| !wanted.contains(a)) {
        if let Err(e) = detach_one(game,*actor) { warn(&e); }
    }
    for actor in wanted {
        if !game.selected.iter().any(|a|a.actor==actor) {
            if let Err(e) = attach(game,actor) { warn(&format!("automatic attach {actor:08X}: {e}")); }
        }
    }
    Ok(())
}
fn bodies(actor: u32) -> Result<Vec<BodyInput>, String> {
    let layout = physical_rig::layout(actor).map_err(error)?;
    let states = physical_rig::body_states(actor).map_err(error)?;
    let n = layout.bodies.len();
    if !(2..=32).contains(&n) || layout.parents.len()!=n || layout.masses.len()!=n {
        return Err("Unsupported or incomplete stock physical rig".into());
    }
    let mut ordered=vec![None;n];
    for state in states {
        let i=usize::from(state.body);
        if i>=n || ordered[i].is_some() { return Err("Invalid stock body index".into()); }
        let parent=layout.parents[i];
        if (i==0 && parent!=-1) || (i>0 && (parent<0 || parent as usize>=i)) {
            return Err("Invalid stock body hierarchy".into());
        }
        let mass=layout.masses[i];
        if !mass.is_finite() || mass<=0.0 { return Err("Invalid stock body mass".into()); }
        let rotation=recovery::normalized([state.rot.x,state.rot.y,state.rot.z,state.rot.w])?;
        let position=va(state.pos).map(|x|x/UNITS);
        if !position.iter().chain(va(state.ang_vel).iter()).all(|x|x.is_finite()) {
            return Err("Invalid stock bone feedback".into());
        }
        ordered[i]=Some(BodyInput { name:layout.bodies[i].clone(),parent,mass,pos:position,rot:rotation,
            lin_vel:[0.0;3],ang_vel:va(state.ang_vel) });
    }
    ordered.into_iter().map(|b|b.ok_or_else(||"Stock rig is not fully built yet".into())).collect()
}
fn contacts(actor: u32, count: usize) -> Result<Vec<ContactInput>, String> {
    physical_rig::contacts(actor).map_err(error)?.into_iter().map(|c| {
        if usize::from(c.body) >= count || !va(c.point).into_iter().chain(va(c.normal)).chain([c.impulse]).all(f32::is_finite) || c.impulse < 0.0 {
            return Err("Invalid host contact".into());
        }
        Ok(ContactInput { body: c.body, point: va(c.point).map(|v| v / UNITS), normal: va(c.normal), impulse: c.impulse / UNITS })
    }).collect()
}
fn hit(frame: &ActorFrameIn, inputs: &[BodyInput]) -> Result<Option<HitInput>, String> {
    let mut selected: Option<HitInput> = None;
    for event in &frame.events {
        let AnimEvent::HitTaken(h) = event else { continue; };
        if !va(h.point).into_iter().chain(va(h.direction)).chain([h.force]).all(f32::is_finite) || h.force < 0.0 {
            return Err("Invalid host hit data".into());
        }
        let point = va(h.point).map(|v| v / UNITS);
        let label = h.body_part.to_ascii_lowercase();
        let body = inputs.iter().position(|b| !label.is_empty() && b.name.to_ascii_lowercase().contains(&label))
            .or_else(|| {
                (point != [0.0; 3]).then(|| inputs.iter().enumerate().min_by(|(_,a),(_,b)| {
                    let distance = |body: &BodyInput| body.pos.iter().zip(point).map(|(a,b)| (f64::from(*a)-f64::from(b)).powi(2)).sum::<f64>();
                    distance(a).total_cmp(&distance(b))
                }).map(|(i,_)| i)).flatten()
            }).unwrap_or_else(|| inputs.iter().position(|b| b.parent < 0).unwrap_or(0));
        let value = HitInput { point, direction: va(h.direction), delta_velocity: h.force / UNITS, body_part: body as u8 };
        if selected.as_ref().is_none_or(|old| value.delta_velocity > old.delta_velocity) { selected = Some(value); }
        info(&format!("hit reaction on {:08X}; part={} shove_delta_v={} m/s direction={:?}", frame.actor, h.body_part, h.force / UNITS, va(h.direction)));
    }
    Ok(selected)
}
fn zero_targets(actor: u32, count: usize, root: usize) -> Result<(), String> {
    let targets: Vec<_> = (0..count).filter(|i| *i != root).map(|i| MotorTarget {
        body: i as u16, rot: types::Quat { x: 0.0, y: 0.0, z: 0.0, w: 1.0 },
        stiffness: 0.0, damping: 0.0, max_torque: 0.0,
    }).collect();
    physical_rig::set_targets(actor, &targets).map_err(error)
}
fn clear_drives(m: &mut Motion) -> Result<(),String> {
    zero_targets(m.actor,m.count,m.root)
}
fn policy(m: &mut Motion, desired: Policy) -> Result<bool, String> {
    if m.policy == Some(desired) { return Ok(false); }
    // Native motor ownership only; no raw torque or COM impulses are emitted.
    clear_drives(m)?;
    let modes: Vec<_> = (0..m.count).map(|i| {
        let mode = match desired {
            Policy::Animation => BodyMode::Kinematic,
            Policy::Limp => BodyMode::Limp,
            Policy::Anchored if i == m.root => BodyMode::Kinematic,
            _ => BodyMode::Powered,
        };
        (i as u16, mode)
    }).collect();
    physical_rig::set_modes(m.actor, &modes).map_err(error)?;
    m.policy = Some(desired);
    m.motor_reported = false;
    m.mode_wait = Some(0.0);
    Ok(true)
}
fn fallback(m: &mut Motion, why: &str) {
    m.failed = true;
    let targets = clear_drives(m);
    let mode = if m.phase == Some(Phase::Dead) { BodyMode::Limp } else { BodyMode::Kinematic };
    let modes: Vec<_> = (0..m.count).map(|i| (i as u16, mode)).collect();
    let modes = physical_rig::set_modes(m.actor, &modes).map_err(error);
    let hit = physical_rig::set_hit_reactions(m.actor, true).map_err(error);
    let death = physical_rig::set_death_hold(m.actor, 0.0).map_err(error);
    warn(&format!("Delirium controller disabled for {:08X}: {why}; fallback results targets={targets:?} modes={modes:?} hits={hit:?} death={death:?}", m.actor));
}
fn apply(m: &mut Motion, inputs: &[BodyInput], out: &FrameOutput, dt: f32) -> Result<(), String> {
    let desired = if out.phase == Phase::Dead || (!out.active && out.root_dynamic) { Policy::Limp }
        else if out.phase == Phase::Recovering || !out.active { Policy::Animation }
        else if out.root_dynamic { Policy::Dynamic } else { Policy::Anchored };
    if out.phase == Phase::Dead {
        physical_rig::set_hit_reactions(m.actor, true).map_err(error)?;
        physical_rig::set_death_hold(m.actor, 0.0).map_err(error)?;
    } else {
        physical_rig::set_hit_reactions(m.actor, out.phase == Phase::Suspended).map_err(error)?;
    }
    // shortcut: anchored upright pelvis preserves native combat eligibility, not physical root stumbling.
    let changed = policy(m, desired)?;
    if matches!(desired, Policy::Animation | Policy::Limp) { return Ok(()); }
    // Stock does not expose body mode flags. Defer after the queued mode change;
    // this is command-order scheduling, not measured mode confirmation.
    if changed { return Ok(()); }
    m.mode_wait = None;
    if !dt.is_finite() || dt<=0.0 { return Err("Invalid motor step time".into()); }
    let goals=m.controller.motor_targets(inputs)?;
    if goals.is_empty() { return Ok(()); }
    let targets: Vec<_>=goals.into_iter().map(|g|MotorTarget { body:g.body,
        rot:types::Quat{x:g.rot[0],y:g.rot[1],z:g.rot[2],w:g.rot[3]},
        stiffness:g.stiffness,damping:g.damping,max_torque:g.max_torque }).collect();
    physical_rig::set_targets(m.actor,&targets).map_err(error)?;
    if !m.motor_reported {
        info(&format!("stock motor targets queued: actor={:08X} count={}",m.actor,targets.len()));
        m.motor_reported=true;
    }
    Ok(())
}
fn initialize(frame: &ActorFrameIn, skeleton: &SkeletonInfo, inputs: &[BodyInput]) -> Result<Motion, String> {
    let root = inputs.iter().position(|b| b.parent < 0).ok_or("Rig has no root")?;
    let assets = ASSETS.lock().map_err(|_| "Asset lock failed")?;
    let assets = assets.as_ref().ok_or("Installed get-up assets were not loaded")?;
    let maps = [recovery::Mapping::new(&assets.clips[0], skeleton)?, recovery::Mapping::new(&assets.clips[1], skeleton)?];
    info(&format!("host rig candidate for {:08X}: {:?}", frame.actor, inputs.iter().enumerate().map(|(i,b)| (i,&b.name,b.parent,b.mass,b.pos)).collect::<Vec<_>>()));
    let recovery_durations = [assets.clips[0].length, assets.clips[1].length];
    let controller = Controller::new(inputs)?;
    let q = recovery::normalized(inputs[root].rot)?;
    let local_forward = recovery::rotate([-q[0],-q[1],-q[2],q[3]], [frame.root.yaw.sin(),frame.root.yaw.cos(),0.0]);
    physical_rig::set_hit_reactions(frame.actor, false).map_err(error)?;
    if let Err(e) = physical_rig::set_death_hold(frame.actor, 3.0) {
        let _ = physical_rig::set_hit_reactions(frame.actor, true);
        return Err(e.message);
    }
    info(&format!("Delirium Agent initialized for {:08X}: {} host bodies; layout={:?}", frame.actor, inputs.len(), inputs.iter().map(|b| (&b.name,b.parent,b.mass)).collect::<Vec<_>>()));
    Ok(Motion { actor: frame.actor, count: inputs.len(), root, controller, maps, recovery_durations, local_forward,
        phase: None, policy: None, mode_wait: None, clip: 0, progress: 0.0, recovery_logged: false, failed: false, elapsed: 0.0, next_diagnostic: 1.0, accumulated: 0.0, pending_hit: None,
        sampled:inputs.to_vec(),sampled_at:0.0,motor_reported:false })
}

struct DeliriumMod;
impl CodeModV04 for DeliriumMod {
    fn init() -> Result<(), String> {
        if motion_types::in_motion_tier() {
            let up = anim_assets::read_game_clip(recovery::PATHS[0]).map_err(error)?;
            let down = anim_assets::read_game_clip(recovery::PATHS[1]).map_err(error)?;
            let assets = recovery::Assets::new([up, down])?;
            info(&format!("installed get-up clips loaded: {}s, {}s", assets.clips[0].length, assets.clips[1].length));
            *ASSETS.lock().map_err(|_| "Asset lock failed")? = Some(assets);
            return Ok(());
        }
        let mut game = GAME.lock().map_err(|_| "Gameplay lock failed")?;
        game.attach = script::register("DV_Attach", &[script::Param { name: "actor".into(), kind: script::ParamType::Ref, optional: true }], script::ParamType::Int).map_err(error)?;
        game.detach = script::register("DV_Detach", &[], script::ParamType::Int).map_err(error)?;
        game.status = script::register("DV_Status", &[], script::ParamType::Int).map_err(error)?;
        game.auto = script::register("DV_Auto", &[script::Param { name: "enabled".into(), kind: script::ParamType::Int, optional: false }], script::ParamType::Int).map_err(error)?;
        publish(&game)?;
        events::subscribe(events::Filter { kind: events::Kind::Tick, subject: None, form: None }).map_err(error)?;
        events::subscribe(events::Filter { kind: events::Kind::GameLoaded, subject: None, form: None }).map_err(error)?;
        events::subscribe(events::Filter { kind: events::Kind::NewGame, subject: None, form: None }).map_err(error)?;
        info("Delirium Agent bridge ready: automatic nearby NPC discovery; DV_Auto 0 stops and releases; DV_Auto 1 resumes");
        Ok(())
    }
    fn call_function(id: u32, args: &[Value], ctx: &CallCtx) -> Result<Value, String> {
        let mut game = GAME.lock().map_err(|_| "Gameplay lock failed")?;
        if id == game.attach {
            game.automatic = false;
            let actor = args.first().and_then(Value::as_form).map(|f| f.raw()).or(ctx.calling_ref).or(ctx.self_ref).ok_or("Select a loaded NPC")?;
            attach(&mut game, actor)?;
            Ok(Value::Int(1))
        } else if id == game.detach { game.automatic = false; detach(&mut game)?; Ok(Value::Int(1)) }
        else if id == game.auto {
            let enabled = args.first().and_then(Value::as_int).ok_or("DV_Auto requires 0 or 1")?;
            if !(0..=1).contains(&enabled) { return Err("DV_Auto requires 0 or 1".into()); }
            game.automatic = enabled == 1;
            game.scan_elapsed = 0.5;
            if !game.automatic { detach(&mut game)?; }
            Ok(Value::Int(enabled))
        }
        else if id == game.status {
            info(&format!("automatic={} selected actors: {:?}",game.automatic,game.selected.iter().map(|a|format!("{:08X}",a.actor)).collect::<Vec<_>>()));
            Ok(Value::Int(game.selected.len() as i32))
        } else { Err("Unknown Delirium function".into()) }
    }
    fn on_event(event: Event) {
        let Ok(mut game) = GAME.lock() else { return; };
        match event {
            Event::Tick(dt) if game.automatic && dt.is_finite() && dt >= 0.0 => {
                game.scan_elapsed += dt.min(1.0);
                if game.scan_elapsed >= 0.5 {
                    game.scan_elapsed = 0.0;
                    if let Err(e) = discover(&mut game) { warn(&format!("NPC discovery deferred: {e}")); }
                }
            }
            Event::GameLoaded | Event::NewGame => {
                if let Err(e) = detach(&mut game) { warn(&e); }
                game.scan_elapsed = 0.5;
            }
            _ => {}
        }
    }
    fn on_shutdown() {
        if motion_types::in_motion_tier() { return; }
        // Host scope retirement releases resources; mutation imports are forbidden here.
        if let Ok(mut game) = GAME.lock() { game.selected.clear(); }
    }
    fn on_motion_prepare(dt: f32, frames: Vec<ActorFrameIn>) -> Vec<MotionOut> {
        let Ok(mut stores) = MOTION.lock() else { return Vec::new(); };
        let present: Vec<_> = frames.iter().map(|f| f.actor).collect();
        let roster: Result<Vec<(u32,u64)>,String> = anim_assets::read_cache_file(ROSTER).map_err(error)
            .and_then(|data|crate::stock_feedback::decode(data.as_deref().unwrap_or(b"DV08")));
        stores.retain(|s| s.owner.is_some_and(|(actor,_)| present.contains(&actor)));
        let mut result = Vec::with_capacity(frames.len());
        for frame in frames {
            let index = match stores.iter().position(|s| s.owner.is_some_and(|(actor,_)|actor==frame.actor)) {
                Some(index) => index,
                None => {
                    if stores.len() >= MAX_ACTORS { continue; }
                    stores.push(MotionStore { owner: None, generation: None, skeleton: None, active: None, refused: false });
                    stores.len()-1
                }
            };
            let store = &mut stores[index];
            result.push(MotionOut { actor: frame.actor, state: SESSION.to_vec(), displacement: vec([0.0;3]), facing: None, pass_through: false, view: None });
            if store.owner != Some((frame.actor, frame.skeleton_id)) || frame.state != SESSION {
                let cached = if store.owner == Some((frame.actor,frame.skeleton_id)) { store.skeleton.clone() } else { None };
                store.owner = Some((frame.actor,frame.skeleton_id));
                store.generation = None;
                store.active = None;
                store.refused = false;
                store.skeleton = frame.skeleton.clone().or(cached);
            } else if frame.skeleton.is_some() { store.skeleton = frame.skeleton.clone(); }
            let generation = match &roster {
                Ok(records) => match records.iter().find(|(actor,_)| *actor==frame.actor) {
                    Some((_,token)) => *token,
                    None => {
                        if let Some(m)=store.active.as_mut().filter(|m|!m.failed) {
                            let _=clear_drives(m);
                            let modes:Vec<_>=(0..m.count).map(|i|(i as u16,BodyMode::Kinematic)).collect();
                            let _=physical_rig::set_modes(m.actor,&modes);
                            let _=physical_rig::set_hit_reactions(m.actor,true);
                            m.failed=true;
                        }
                        continue;
                    }
                },
                Err(e) => { if let Some(m)=store.active.as_mut().filter(|m|!m.failed) { fallback(m,e); } continue; }
            };
            if store.generation != Some(generation) {
                // Motion state/skeleton IDs can survive destroy/recreate.
                // Only this never-reused owned rig identity starts a new lifetime.
                store.active = None;
                store.refused = false;
                store.generation = Some(generation);
            }
            if store.refused { continue; }
            let mut inputs = match bodies(frame.actor) {
                Ok(b) => b,
                Err(e) => {
                    if let Some(m) = store.active.as_mut().filter(|m| !m.failed) {
                        if m.phase == Some(Phase::Dead) {
                            info(&format!("native death handoff: actor={:08X}; mod rig retired", m.actor));
                            m.failed = true;
                        } else { fallback(m,&format!("rig unavailable: {e}")); }
                    }
                    continue;
                }
            };
            if store.active.is_none() {
                let Some(skeleton) = store.skeleton.as_ref() else { continue; };
                match initialize(&frame,skeleton,&inputs) {
                    Ok(m) => store.active = Some(m),
                    Err(e) => { warn(&format!("Delirium Agent refused rig: {e}")); store.refused = true; continue; }
                }
            }
            let m = store.active.as_mut().unwrap();
            if m.failed { continue; }
            let step = (|| -> Result<Option<(FrameOutput,f32)>,String> {
                let next_step = actuation::advance_clock(&mut m.accumulated, dt)?;
                let feedback = contacts(frame.actor,inputs.len())?;
                let center = physical_rig::center_of_mass(frame.actor).map_err(error)?;
                if !va(center.pos).into_iter().chain(va(center.vel)).chain([center.mass]).all(f32::is_finite) || center.mass <= 0.0 { return Err("Invalid host COM feedback".into()); }
                m.elapsed += dt;
                if next_step.is_some() {
                    crate::stock_feedback::velocities(&m.sampled,&mut inputs,m.elapsed-m.sampled_at)?;
                    m.sampled=inputs.clone();
                    m.sampled_at=m.elapsed;
                }
                if m.elapsed >= m.next_diagnostic {
                    let peak = |angular: bool| inputs.iter().map(|b| {
                        let values = if angular { b.ang_vel } else { b.lin_vel };
                        values.into_iter().map(|v| v*v).sum::<f32>().sqrt()
                    }).fold(0.0_f32, f32::max);
                    info(&format!("support telemetry actor={:08X} t={:.1} stage={:?} contacts={} capsule_grounded={} peak_linear={:.3} peak_angular={:.3} com_velocity={:?}",m.actor,m.elapsed,m.phase,feedback.len(),frame.ground.grounded,peak(false),peak(true),va(center.vel).map(|v|v/UNITS)));
                    m.next_diagnostic += 1.0;
                }
                if let Some(hit) = hit(&frame,&inputs)? {
                    if m.pending_hit.as_ref().is_none_or(|old| hit.delta_velocity >= old.delta_velocity) {
                        m.pending_hit = Some(hit);
                    }
                }
                let Some(step_dt) = next_step else { return Ok(None); };
                // Stock mode commands are ordered, not observable mode snapshots.
                // Refresh only under prior native-animation ownership, never dynamic output.
                if matches!(m.phase, None | Some(Phase::Balancing))
                    && matches!(m.policy, None | Some(Policy::Animation))

                    && !frame.flags.contains(FrameFlags::DEAD)
                    && !frame.flags.contains(FrameFlags::SUSPENDED) {
                    m.controller.set_animation_reference(&inputs)?;
                }
                m.controller.step(FrameInput { bodies: &inputs, contacts: &feedback, hit: m.pending_hit.take(), dt: step_dt,
                    dead: frame.flags.contains(FrameFlags::DEAD), suspended: frame.flags.contains(FrameFlags::SUSPENDED), grounded: frame.ground.grounded }).map(|out| Some((out, step_dt)))
            })();
            match step {
                Ok(None) => continue,
                Ok(Some((out, step_dt))) => {
                    if m.phase != Some(out.phase) {
                        info(&format!("actor={:08X} phase={:?}",m.actor,out.phase));
                        if out.phase == Phase::Recovering {
                            let forward = recovery::rotate(recovery::normalized(inputs[m.root].rot).unwrap_or([0.0,0.0,0.0,1.0]),m.local_forward);
                            m.clip = usize::from(forward[2] < 0.0);
                            if let Err(e) = m.controller.set_recovery_duration(m.recovery_durations[m.clip]) {
                                fallback(m, &e);
                                continue;
                            }
                            m.recovery_logged = false;
                            info(&format!("get-up clip selected: {}",recovery::PATHS[m.clip]));
                        }
                    }
                    m.phase = Some(out.phase);
                    m.progress = out.recovery;
                    if let Err(e) = apply(m,&inputs,&out,step_dt) { fallback(m,&e); }
                }
                Err(e) => fallback(m,&e),
            }
        }
        result
    }
    fn on_pose_finalize(_dt: f32, posts: Vec<ActorPost>) -> Vec<PoseOut> {
        let Ok(mut stores) = MOTION.lock() else { return Vec::new(); };
        let Ok(assets) = ASSETS.lock() else { return Vec::new(); };
        let Some(assets) = assets.as_ref() else { return Vec::new(); };
        let mut output = Vec::new();
        for post in posts {
            let Some(m) = stores.iter_mut().filter_map(|s|s.active.as_mut()).find(|m|m.actor==post.actor) else { continue; };
            if m.failed || m.phase != Some(Phase::Recovering) { continue; }
            let Some(vanilla) = post.vanilla_pose.as_ref() else { fallback(m,"missing vanilla get-up pose"); continue; };
            match m.maps[m.clip].pose(m.actor,&assets.clips[m.clip],vanilla,m.progress) {
                Ok(pose) => {
                    if !m.recovery_logged { info(&format!("get-up clip sampling active: actor={:08X}",m.actor)); m.recovery_logged = true; }
                    output.push(pose);
                }
                Err(e) => { fallback(m,&e); }
            }
        }
        output
    }
}
export_codemod_v04!(DeliriumMod);
