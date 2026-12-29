//! Coherent bone-frame velocity estimation for the stock position-servo adapter.
use crate::controller::BodyInput;

/// Stock publishes bone poses with COM velocities. Never combine those origins.
/// This estimates bone-origin velocity instead; it is not measured COM feedback.
pub fn velocities(previous: &[BodyInput], current: &mut [BodyInput], dt: f32) -> Result<(), String> {
    if previous.len() != current.len() || !dt.is_finite() || !(1e-6..=5.0).contains(&dt) {
        return Err("invalid bone feedback history or interval".into());
    }
    let mut values = Vec::with_capacity(current.len());
    for (a,b) in previous.iter().zip(current.iter()) {
        if a.name != b.name || a.parent != b.parent { return Err("bone feedback layout changed".into()); }
        let mut velocity = [0.;3];
        for axis in 0..3 {
            let x=f64::from(a.pos[axis]); let y=f64::from(b.pos[axis]);
            let v=(y-x)/f64::from(dt);
            if !x.is_finite() || !y.is_finite() || x.abs()>1e6 || y.abs()>1e6 || !v.is_finite() || v.abs()>150. {
                return Err("invalid or excessive bone-origin velocity".into());
            }
            velocity[axis]=v as f32;
        }
        values.push(velocity);
    }
    for (body,value) in current.iter_mut().zip(values) { body.lin_vel=value; }
    Ok(())
}

/// Per-actor owned rig tokens, published from gameplay to the separate motion VM.
pub fn encode(roster: &[(u32,u64)]) -> Result<Vec<u8>,String> {
    if roster.len()>4 { return Err("attachment budget exceeded".into()); }
    let mut bytes=b"DV08".to_vec(); let mut seen=Vec::new();
    for &(actor,token) in roster {
        if actor==0 || actor==0x14 || token==0 || seen.contains(&actor) { return Err("invalid attachment roster".into()); }
        seen.push(actor); bytes.extend(actor.to_le_bytes()); bytes.extend(token.to_le_bytes());
    }
    Ok(bytes)
}
pub fn decode(bytes: &[u8]) -> Result<Vec<(u32,u64)>,String> {
    if !bytes.starts_with(b"DV08") || bytes.len()<4 || (bytes.len()-4)%12!=0 || bytes.len()>52 {
        return Err("invalid attachment roster bytes".into());
    }
    let roster: Vec<_>=bytes[4..].chunks_exact(12).map(|c| (u32::from_le_bytes(c[..4].try_into().unwrap()),u64::from_le_bytes(c[4..].try_into().unwrap()))).collect();
    encode(&roster)?; Ok(roster)
}
#[cfg(test)] mod tests {
    use super::*;
    fn b(x:f32)->BodyInput { BodyInput{name:"Pelvis".into(),parent:-1,mass:10.,pos:[x,0.,1.],rot:[0.,0.,0.,1.],lin_vel:[99.;3],ang_vel:[0.;3]} }
    #[test] fn coherent_bone_velocity_and_transactional_invalid_feedback() {
        let mut current=vec![b(1.)]; velocities(&[b(0.)],&mut current,0.5).unwrap(); assert_eq!(current[0].lin_vel,[2.,0.,0.]);
        let before=current[0].lin_vel; assert!(velocities(&[b(-1e30)],&mut current,0.5).is_err()); assert_eq!(current[0].lin_vel,before);
        assert!(velocities(&[b(0.)],&mut current,f32::NAN).is_err());
    }
    #[test] fn attachment_identity_roundtrip_and_fail_closed() {
        let roster=vec![(0x104c80,4),(0x104f08,9)]; assert_eq!(decode(&encode(&roster).unwrap()).unwrap(),roster);
        assert!(encode(&[(0x14,1)]).is_err()); assert!(encode(&[(1,2),(1,3)]).is_err()); assert!(decode(b"DV08a").is_err());
        assert_ne!(encode(&[(1,2)]).unwrap(),encode(&[(1,3)]).unwrap());
    }
}
