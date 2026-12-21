//! Samples installed game clips. No game assets are bundled or synthesized.
use nvforever_codemod::{types::{Quat, Vec3}, v04::{anim_assets::{GameClip, GameClipTrack}, BonePose, PoseOut, SkeletonInfo}};

pub const PATHS: [&str; 2] = [
    "meshes/characters/_male/idleanims/mt_knockdownfaceup.kf",
    "meshes/characters/_male/idleanims/mt_knockdownfacedown.kf",
];
pub struct Assets { pub clips: [GameClip; 2] }
pub struct Mapping { tracks: Vec<(usize, usize)>, count: usize }

pub fn normalized(q: [f32; 4]) -> Result<[f32; 4], String> {
    let n = q.iter().map(|v| v*v).sum::<f32>();
    if !n.is_finite() || n < 1e-10 { return Err("Invalid clip quaternion".into()); }
    Ok(q.map(|v| v/n.sqrt()))
}
pub fn slerp(a: [f32; 4], b: [f32; 4], t: f32) -> [f32; 4] {
    let a = normalized(a).expect("validated quaternion");
    let mut b = normalized(b).expect("validated quaternion");
    let mut dot: f32 = a.iter().zip(b).map(|(a,b)| a*b).sum();
    if dot < 0.0 { b = b.map(|v| -v); dot = -dot; }
    let t = t.clamp(0.0,1.0);
    let (u,v) = if dot > 0.9995 { (1.0-t,t) } else {
        let angle = dot.clamp(-1.0,1.0).acos();
        (((1.0-t)*angle).sin()/angle.sin(),(t*angle).sin()/angle.sin())
    };
    normalized(std::array::from_fn(|i| a[i]*u+b[i]*v)).expect("unit slerp")
}
pub fn rotate(q: [f32;4], v: [f32;3]) -> [f32;3] {
    let u = [q[0],q[1],q[2]];
    let cross = |a:[f32;3], b:[f32;3]| [a[1]*b[2]-a[2]*b[1],a[2]*b[0]-a[0]*b[2],a[0]*b[1]-a[1]*b[0]];
    let t = cross(u,v).map(|x| 2.0*x); let c = cross(u,t);
    std::array::from_fn(|i| v[i]+q[3]*t[i]+c[i])
}
fn qa(q: Quat) -> [f32;4] { [q.x,q.y,q.z,q.w] }
fn quat(q: [f32;4]) -> Quat { Quat { x:q[0],y:q[1],z:q[2],w:q[3] } }
fn va(v: Vec3) -> [f32;3] { [v.x,v.y,v.z] }
fn vec(v: [f32;3]) -> Vec3 { Vec3 { x:v[0],y:v[1],z:v[2] } }
fn interval(len: usize, time: f32, rate: f32) -> (usize, usize, f32) {
    let at = (time*rate).clamp(0.0,(len-1) as f32);
    let i = at.floor() as usize; (i,(i+1).min(len-1),at-i as f32)
}
fn sample(track: &GameClipTrack, base: BonePose, time: f32, rate: f32) -> BonePose {
    let rot = if track.rotations.is_empty() { base.rot } else {
        let (i,j,t) = interval(track.rotations.len(),time,rate);
        quat(slerp(qa(track.rotations[i]),qa(track.rotations[j]),t))
    };
    let pos = if track.positions.is_empty() { base.pos } else {
        let (i,j,t) = interval(track.positions.len(),time,rate);
        let a = va(track.positions[i]); let b = va(track.positions[j]);
        vec(std::array::from_fn(|k| a[k]+(b[k]-a[k])*t))
    };
    BonePose { rot,pos }
}
impl Assets {
    pub fn new(clips: [GameClip;2]) -> Result<Self,String> {
        for clip in &clips {
            if !clip.length.is_finite() || clip.length<=0.0 || clip.length>60.0 || !clip.rate.is_finite() || clip.rate<=0.0 || clip.rate>240.0 || clip.tracks.len()>256 {
                return Err("Invalid installed get-up clip metadata".into());
            }
            for track in &clip.tracks {
                for q in &track.rotations { normalized(qa(*q))?; }
                if track.positions.iter().any(|v| !va(*v).iter().all(|x| x.is_finite())) { return Err("Non-finite clip position".into()); }
            }
        }
        Ok(Self { clips })
    }
}
impl Mapping {
    pub fn new(clip: &GameClip, skeleton: &SkeletonInfo) -> Result<Self,String> {
        let mut tracks = Vec::new();
        for (t,track) in clip.tracks.iter().enumerate() {
            if track.rotations.is_empty() && track.positions.is_empty() { continue; }
            if let Some(b) = skeleton.names.iter().position(|n| n.eq_ignore_ascii_case(&track.bone)) {
                if skeleton.accum_root == Some(b as u32) || skeleton.non_accum_root == Some(b as u32) || skeleton.parents.get(b).is_none_or(|p| *p<0) { continue; }
                if tracks.iter().any(|(_,bone)| *bone==b) { return Err("Duplicate recovery bone track".into()); }
                tracks.push((t,b));
            }
        }
        if tracks.len()<6 || !tracks.iter().any(|(_,b)| skeleton.names[*b].eq_ignore_ascii_case("Bip01 Pelvis")) {
            return Err("Installed get-up clip does not map to this skeleton (pelvis and six tracks required)".into());
        }
        Ok(Self { tracks,count:skeleton.names.len() })
    }
    pub fn pose(&self, actor: u32, clip: &GameClip, vanilla: &[BonePose], progress: f32) -> Result<PoseOut,String> {
        if vanilla.len()!=self.count || !progress.is_finite() { return Err("Missing or changed vanilla recovery pose".into()); }
        let p = progress.clamp(0.0,1.0);
        let time = p*clip.length;
        let weight = (time/0.2).min((clip.length-time)/0.2).clamp(0.0,1.0);
        let weight = weight*weight*(3.0-2.0*weight);
        let mut pose = vanilla.to_vec(); let mut mask = vec![0u64;pose.len().div_ceil(64)];
        for &(t,b) in &self.tracks {
            let base = vanilla[b];
            normalized(qa(base.rot))?;
            if !va(base.pos).iter().all(|v| v.is_finite()) { return Err("Invalid vanilla pose".into()); }
            let at = sample(&clip.tracks[t],base,time,clip.rate);
            let a = va(base.pos); let z = va(at.pos);
            pose[b] = BonePose { rot:quat(slerp(qa(base.rot),qa(at.rot),weight)), pos:vec(std::array::from_fn(|i| a[i]+(z[i]-a[i])*weight)) };
            mask[b/64] |= 1u64 << (b%64);
        }
        Ok(PoseOut { actor,pose,mask })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shortest_slerp_normalizes_antipodes() {
        assert_eq!(slerp([0.0,0.0,0.0,2.0],[0.0,0.0,0.0,-1.0],0.5),[0.0,0.0,0.0,1.0]);
        let q = slerp([0.0,0.0,0.0,1.0],[0.0,0.0,1.0,0.0],0.5);
        assert!((q[2]-0.5f32.sqrt()).abs()<1e-5);
    }
    fn fixture() -> (GameClip,SkeletonInfo) {
        let names = vec!["Root","Bip01 Pelvis","B","C","D","E","F","Untouched"];
        let clip = GameClip { name:"test".into(),length:2.0,rate:1.0,looping:false,text_keys:vec![],tracks:names[0..7].iter().map(|n| GameClipTrack { bone:n.to_string(),rotations:vec![BonePose::IDENTITY.rot;3],positions:vec![vec([0.0;3]),vec([10.0;3]),vec([20.0;3])] }).collect() };
        let skeleton = SkeletonInfo { skeleton_id:1,skeleton_path:String::new(),names:names.iter().map(|s| s.to_string()).collect(),parents:vec![-1,0,1,1,1,1,1,1],rest:vec![BonePose::IDENTITY;8],accum_root:Some(0),non_accum_root:None };
        (clip,skeleton)
    }
    #[test]
    fn real_duration_linear_position_mask_and_root_preservation() {
        let (clip,skel) = fixture(); let map = Mapping::new(&clip,&skel).unwrap();
        let vanilla = vec![BonePose::IDENTITY;8];
        let out = map.pose(42,&clip,&vanilla,0.25).unwrap();
        assert_eq!(out.pose[1].pos.x,5.0);
        assert_eq!(out.mask,vec![0b01111110]);
        assert_eq!(out.pose[0].pos.x,0.0); assert_eq!(out.pose[7].pos.x,0.0);
        for p in [0.0,1.0] { assert_eq!(map.pose(42,&clip,&vanilla,p).unwrap().pose[1].pos.x,0.0); }
        assert!(map.pose(42,&clip,&vanilla[..7],0.5).is_err());
    }
    #[test]
    fn bad_clip_and_missing_pelvis_fail_explicitly() {
        let (mut clip,skel)=fixture(); clip.length=f32::NAN;
        assert!(Assets::new([clip.clone(),clip]).is_err());
        let (mut clip,skel2)=fixture(); clip.tracks.retain(|t| t.bone!="Bip01 Pelvis");
        assert!(Mapping::new(&clip,&skel2).is_err());
        assert_eq!(skel.names.len(),8);
    }
}
