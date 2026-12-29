//! Exact-COM linear game-unit impulses; WORLD angular impulses stay SI.
use crate::{controller::{BodyForce, JointTorque}, dynamics::{self, Inertia}};
pub const UNITS: f32 = 70.0;
pub const MAX_DT: f32 = 0.05;
pub const MAX_FORCE: f32 = 4000.0;
pub const MAX_TORQUE: f32 = 500.0;

#[derive(Clone, Copy)]
pub struct Body {
    pub parent: Option<u16>,
    pub mass: f32,
    pub dynamic: bool,
    pub kinematic: bool,
    /// None is unsupported on a dynamic body; only kinematic endpoints skip it.
    pub inertia: Option<Inertia>,
}
pub struct JointImpulse { pub child: u16, pub angular_impulse: [f32;3] }
pub struct ComImpulse { pub body: u16, pub linear_impulse: [f32;3], pub angular_impulse: [f32;3] }

pub fn advance_clock(accumulated: &mut f32, dt: f32) -> Result<Option<f32>, String> {
    if !dt.is_finite() || dt < 0.0 || !accumulated.is_finite() || *accumulated < 0.0 || *accumulated > MAX_DT {
        return Err("Invalid frame time or clock state".into());
    }
    if dt == 0.0 { return Ok(None); }
    // A render hitch is valid, not corrupt physics input. Dilate solver time
    // instead of replaying unbounded stale feedback or issuing a huge impulse.
    *accumulated += dt.min(MAX_DT);
    if *accumulated < 1.0/240.0 { return Ok(None); }
    let step = accumulated.min(MAX_DT);
    *accumulated -= step;
    Ok(Some(step))
}

pub fn scale(a: [f32; 3], s: f32) -> [f32; 3] { a.map(|v| v*s) }
pub fn add(a: [f32; 3], b: [f32; 3]) -> [f32; 3] { std::array::from_fn(|i| a[i]+b[i]) }
pub fn bounded(v: [f32; 3], cap: f32) -> Result<[f32; 3], String> {
    if !v.iter().all(|x| x.is_finite()) || !cap.is_finite() || cap < 0.0 {
        return Err("Invalid actuation vector or ceiling".into());
    }
    let n = v.iter().map(|x| f64::from(*x).powi(2)).sum::<f64>().sqrt();
    Ok(scale(v, if n > f64::from(cap) { (f64::from(cap)/n) as f32 } else { 1.0 }))
}

pub fn checked_parent(body: usize, live: Option<u16>, expected: i32) -> Result<i32,String> {
    let parent = live.map(i32::from).unwrap_or(-1);
    if parent != expected || (body == 0 && parent != -1)
        || (body > 0 && (parent < 0 || parent as usize >= body)) {
        return Err("Live joint edge/root does not match ordered rig layout (possibly cut)".into());
    }
    Ok(parent)
}

pub fn modes_ready(bodies: &[Body], root: usize, root_dynamic: bool) -> bool {
    root < bodies.len() && bodies.iter().enumerate().all(|(i,b)| {
        if i == root && !root_dynamic { b.kinematic && !b.dynamic }
        else { b.dynamic && !b.kinematic }
    })
}

/// A same-call mode write never makes its old snapshot usable. A short,
/// explicit handoff may wait; a later unexpected kinematic body is a fault.
pub fn snapshot_ready(bodies: &[Body], root: usize, root_dynamic: bool, changed: bool, wait: &mut Option<f32>, dt: f32) -> Result<bool,String> {
    if !dt.is_finite() || dt <= 0.0 || dt > MAX_DT { return Err("Invalid mode handoff timestep".into()); }
    if changed { *wait = Some(0.0); return Ok(false); }
    if !modes_ready(bodies,root,root_dynamic) {
        let elapsed = wait.as_mut().ok_or("Unexpected stale/kinematic powered-body snapshot")?;
        *elapsed += dt;
        if *elapsed > 0.25 { return Err("Published body modes did not complete ownership transition".into()); }
        return Ok(false);
    }
    *wait = None;
    Ok(true)
}

/// Build the entire frame before emitting anything: all edge reactions and
/// external moments share one measured-inertia angular response ceiling.
pub fn prepare(bodies: &[Body], torques: &[JointTorque], forces: &[BodyForce], dt: f32) -> Result<(Vec<JointImpulse>,Vec<ComImpulse>), String> {
    let n = bodies.len();
    if n == 0 || n > 64 || torques.len() > n || forces.len() > n || !dt.is_finite() || dt <= 0.0 || dt > MAX_DT {
        return Err("Invalid actuation frame size or timestep".into());
    }
    let mut net = vec![[0.0;3];n];
    let mut inertias = vec![None;n];
    let mut seen = vec![false;n];
    let mut joints = Vec::with_capacity(torques.len());
    let mut com = Vec::with_capacity(forces.len());
    let mut participate = |i: usize, j: [f32;3]| -> Result<(),String> {
        let b = &bodies[i];
        if b.kinematic && !b.dynamic { return Ok(()); }
        if !b.dynamic || b.kinematic { return Err(format!("Body {i} is not a dynamic or kinematic endpoint")); }
        inertias[i] = Some(b.inertia.ok_or_else(|| format!("Body {i}: unsupported measured angular inertia"))?);
        net[i] = add(net[i],j);
        Ok(())
    };
    for t in torques {
        let i = usize::from(t.body);
        if i >= n || seen[i] { return Err("Invalid or duplicate Agent joint torque".into()); }
        seen[i] = true;
        let p = bodies[i].parent.map(usize::from).ok_or("Joint has no live parent")?;
        if p >= n || p == i { return Err("Invalid live joint parent".into()); }
        let j = scale(bounded(t.torque,MAX_TORQUE)?,dt);
        participate(i,j)?;
        participate(p,scale(j,-1.0))?;
        joints.push(JointImpulse { child:t.body, angular_impulse:j });
    }
    seen.fill(false);
    for f in forces {
        let i = usize::from(f.body);
        if i >= n || seen[i] { return Err("Invalid or duplicate Agent body force".into()); }
        seen[i] = true;
        let b = &bodies[i];
        // Only the host's explicit anchored root may be skipped, by its caller.
        if !b.dynamic || b.kinematic { return Err("COM impulse requires published dynamic snapshot".into()); }
        if !b.mass.is_finite() || b.mass <= 0.0 { return Err("Invalid measured actuation mass".into()); }
        let linear = scale(bounded(f.force,(b.mass*9.81*4.0).min(MAX_FORCE))?,dt*UNITS);
        let angular = scale(bounded(f.torque,MAX_TORQUE)?,dt);
        participate(i,angular)?;
        com.push(ComImpulse { body:f.body, linear_impulse:linear, angular_impulse:angular });
    }
    let s = dynamics::common_scale(&net,&inertias,80.0*dt)?;
    for j in &mut joints { j.angular_impulse = scale(j.angular_impulse,s); }
    for c in &mut com { c.angular_impulse = scale(c.angular_impulse,s); }
    Ok((joints,com))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{controller::{JointTorque, BodyForce}, dynamics::Inertia};
    fn body(parent: Option<u16>) -> Body {
        let turn = std::f32::consts::FRAC_1_SQRT_2;
        Body { parent, mass: 2.0, dynamic: true, kinematic: false,
            inertia: Some(Inertia { principal: [0.01,0.1,0.3], world_rotation: [0.0,0.0,turn,turn] }) }
    }
    #[test]
    fn clock_accumulates_fast_frames_and_bounds_real_hitches() {
        let mut accumulated = 0.0;
        assert_eq!(advance_clock(&mut accumulated,0.001).unwrap(),None);
        assert_eq!(advance_clock(&mut accumulated,0.003).unwrap(),None);
        let step = advance_clock(&mut accumulated,0.2).unwrap().unwrap();
        assert!(step <= MAX_DT);
        assert!(accumulated < 1.0/240.0);
        assert_eq!(advance_clock(&mut accumulated,0.0).unwrap(),None);
        let previous = accumulated;
        assert!(advance_clock(&mut accumulated,f32::NAN).is_err());
        assert!(advance_clock(&mut accumulated,-0.1).is_err());
        assert_eq!(accumulated,previous);
    }
    #[test]
    fn measured_whole_frame_bound_preserves_every_edge_reaction() {
        let bodies = [body(None), body(Some(0)), body(Some(0))];
        let joints = [JointTorque {body:1,torque:[0.0,-0.5,0.0]}, JointTorque {body:2,torque:[0.0,-0.5,0.0]}];
        let forces = [BodyForce {body:0,force:[0.0;3],torque:[0.0,0.5,0.0]}];
        let (j,c) = prepare(&bodies,&joints,&forces,0.02).unwrap();
        // Root gets +.01 +.01 +.01 before scaling: delta omega=3 > 1.6.
        let s = j[0].angular_impulse[1] / -0.01;
        assert!((s - 1.6/3.0).abs() < 1e-5);
        assert_eq!(j[0].angular_impulse,j[1].angular_impulse);
        assert!((c[0].angular_impulse[1] / 0.01 - s).abs() < 1e-6);
        let root = c[0].angular_impulse[1] - j[0].angular_impulse[1] - j[1].angular_impulse[1];
        assert!((root / 0.01 - 1.6).abs() < 1e-5);
        let total = add(add([0.0,root,0.0],j[0].angular_impulse),j[1].angular_impulse);
        assert!((total[1] - c[0].angular_impulse[1]).abs() < 1e-7);
        let mut invalid = bodies;
        invalid[0].inertia = None;
        assert!(prepare(&invalid,&joints,&forces,0.02).is_err());
        invalid[0].dynamic = false; invalid[0].kinematic = true;
        let (j,_) = prepare(&invalid,&joints,&[],0.02).unwrap();
        assert_eq!(j[0].angular_impulse,[0.0,-0.01,0.0]);
    }
    #[test]
    fn com_force_has_no_bone_lever_and_linear_units_convert_once() {
        let bodies = [body(None)];
        let force = [BodyForce {body:0,force:[100.0,0.0,0.0],torque:[0.0;3]}];
        let (_,c) = prepare(&bodies,&[],&force,0.02).unwrap();
        // No application point exists in this COM command: no bone lever can enter.
        let cap = 2.0*9.81*4.0*0.02*UNITS;
        assert!((c[0].linear_impulse[0]-cap).abs() < 1e-4);
        assert_eq!(c[0].angular_impulse,[0.0;3]);
        let force = [BodyForce {body:0,force:[10.0,0.0,0.0],torque:[0.0;3]}];
        assert_eq!(prepare(&bodies,&[],&force,0.02).unwrap().1[0].linear_impulse,[14.0,0.0,0.0]);
    }
    #[test]
    fn snapshot_modes_distinguish_anchored_root_and_pending_powered_limbs() {
        let mut bodies = [body(None),body(Some(0))];
        assert!(!modes_ready(&bodies,0,false));
        bodies[0].dynamic=false; bodies[0].kinematic=true; bodies[0].inertia=None;
        assert!(modes_ready(&bodies,0,false));
        assert!(!modes_ready(&bodies,0,true));
        bodies[1].dynamic=false; bodies[1].kinematic=true;
        assert!(!modes_ready(&bodies,0,false));
        let force = [BodyForce {body:1,force:[1.0,0.0,0.0],torque:[0.0;3]}];
        assert!(prepare(&bodies,&[],&force,0.02).is_err());
    }
    #[test]
    fn mode_handoff_never_uses_same_call_snapshot_and_rejects_stale_modes() {
        let mut bodies = [body(None),body(Some(0))];
        let mut wait = None;
        assert!(!snapshot_ready(&bodies,0,true,true,&mut wait,0.02).unwrap());
        assert!(snapshot_ready(&bodies,0,true,false,&mut wait,0.02).unwrap());
        assert!(wait.is_none());
        bodies[1].dynamic=false; bodies[1].kinematic=true;
        assert!(snapshot_ready(&bodies,0,true,false,&mut wait,0.02).is_err());
        assert!(!snapshot_ready(&bodies,0,true,true,&mut wait,0.02).unwrap());
        for _ in 0..10 { assert!(!snapshot_ready(&bodies,0,true,false,&mut wait,0.02).unwrap()); }
        bodies[1].dynamic=true; bodies[1].kinematic=false;
        assert!(snapshot_ready(&bodies,0,true,false,&mut wait,0.02).unwrap());
        bodies[1].dynamic=false; bodies[1].kinematic=true;
        assert!(!snapshot_ready(&bodies,0,true,true,&mut wait,0.02).unwrap());
        let mut expired=false;
        for _ in 0..20 {
            if snapshot_ready(&bodies,0,true,false,&mut wait,0.02).is_err() { expired=true; break; }
        }
        assert!(expired);
    }
    #[test]
    fn live_edge_must_match_layout_with_one_ordered_root() {
        assert_eq!(checked_parent(0,None,-1).unwrap(),-1);
        assert_eq!(checked_parent(2,Some(0),0).unwrap(),0);
        assert!(checked_parent(0,Some(1),1).is_err());
        assert!(checked_parent(1,None,-1).is_err());
        assert!(checked_parent(2,None,0).is_err());
        assert!(checked_parent(2,Some(1),0).is_err());
        assert!(checked_parent(2,Some(2),2).is_err());
        assert!(checked_parent(2,Some(99),99).is_err());
    }
    #[test]
    fn rejects_invalid_frames_and_outputs_before_emission() {
        let bodies = [body(None),body(Some(0))];
        let mut joints = [JointTorque {body:1,torque:[0.0;3]}];
        assert!(prepare(&bodies,&joints,&[],0.2).is_err());
        joints[0].torque[0] = f32::NAN;
        assert!(prepare(&bodies,&joints,&[],0.02).is_err());
        joints[0].torque = [0.0;3];
        assert!(prepare(&bodies,&[joints[0].clone(),joints[0].clone()],&[],0.02).is_err());
        joints[0].body = 0;
        assert!(prepare(&bodies,&joints,&[],0.02).is_err());
        assert!(bounded([f32::MAX;3],MAX_TORQUE).unwrap().iter().all(|x| x.is_finite()));
        assert!(bounded([0.0;3],-1.0).is_err());
    }
}
