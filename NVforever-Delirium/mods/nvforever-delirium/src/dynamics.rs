//! SI angular impulse bounds using measured principal inertias and world frames.
#[derive(Clone, Copy)]
pub struct Inertia {
    pub principal: [f32; 3],
    pub world_rotation: [f32; 4],
}

/// Return one impulse; apply its exact negative to the other joint body.
pub fn bound_pair(impulse: [f32; 3], child: Inertia, parent: Option<Inertia>, maximum_delta: f32) -> Result<[f32; 3], String> {
    if !impulse.iter().all(|v| v.is_finite()) || !maximum_delta.is_finite() || maximum_delta <= 0.0 {
        return Err("Invalid angular impulse or velocity-change ceiling".into());
    }
    let mut change = angular_change(impulse, child)?;
    if let Some(parent) = parent { change = change.max(angular_change(impulse, parent)?); }
    let scale = if change > f64::from(maximum_delta) { f64::from(maximum_delta) / change } else { 1.0 };
    Ok(impulse.map(|v| (f64::from(v) * scale) as f32))
}

/// One scale for the complete actor's net body impulses; None is a real
/// kinematic endpoint, never an unsupported dynamic tensor.
pub fn common_scale(net: &[[f32; 3]], inertias: &[Option<Inertia>], maximum_delta: f32) -> Result<f32, String> {
    if net.len() != inertias.len() || !maximum_delta.is_finite() || maximum_delta <= 0.0 {
        return Err("Invalid whole-frame angular bound".into());
    }
    let mut peak = 0.0_f64;
    for (impulse, inertia) in net.iter().zip(inertias) {
        if !impulse.iter().all(|v| v.is_finite()) { return Err("Non-finite aggregate angular impulse".into()); }
        if let Some(inertia) = inertia { peak = peak.max(angular_change(*impulse, *inertia)?); }
    }
    Ok(if peak > f64::from(maximum_delta) { (f64::from(maximum_delta) / peak) as f32 } else { 1.0 })
}

fn angular_change(impulse: [f32; 3], inertia: Inertia) -> Result<f64, String> {
    if !inertia.principal.iter().all(|v| v.is_finite() && *v > 0.0)
        || !inertia.world_rotation.iter().all(|v| v.is_finite()) {
        return Err("Invalid measured principal inertia or frame".into());
    }
    let mut q = inertia.world_rotation.map(f64::from);
    let norm = q.iter().map(|v| v*v).sum::<f64>().sqrt();
    if norm < 1e-12 { return Err("Degenerate inertia frame".into()); }
    q = q.map(|v| v / norm);
    // Rotate the world impulse into the measured principal frame. Rotation
    // preserves the norm, so no second world rotation is needed for the bound.
    let u = [-q[0],-q[1],-q[2]];
    let cross = |a: [f64;3], b: [f64;3]| [a[1]*b[2]-a[2]*b[1],a[2]*b[0]-a[0]*b[2],a[0]*b[1]-a[1]*b[0]];
    let v = impulse.map(f64::from);
    let t = cross(u,v).map(|x| 2.0*x);
    let c = cross(u,t);
    let local: [f64;3] = std::array::from_fn(|i| v[i] + q[3]*t[i] + c[i]);
    Ok(local.into_iter().zip(inertia.principal).map(|(j,m)| (j/f64::from(m)).powi(2)).sum::<f64>().sqrt())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn whole_frame_scale_accounts_for_incident_sum_and_rotated_inertia() {
        let turn = std::f32::consts::FRAC_1_SQRT_2;
        let inertia = Inertia { principal: [0.01,0.1,0.3], world_rotation: [0.0,0.0,turn,turn] };
        // Two incoming reactions plus an external impulse all act along world Y
        // (the weak principal X axis). Per-edge caps miss this combined response.
        let net = [[0.0,0.03,0.0], [0.0,-0.01,0.0], [0.0,-0.01,0.0]];
        let s = common_scale(&net, &[Some(inertia);3], 1.0).unwrap();
        assert!((s - 1.0/3.0).abs() < 1e-5);
        for impulse in net {
            assert!(angular_change(impulse.map(|v| v*s), inertia).unwrap() <= 1.00001);
        }
        assert!(common_scale(&net, &[Some(Inertia { principal:[0.0;3], ..inertia });3], 1.0).is_err());
        assert!(common_scale(&net, &[None;3], 1.0).is_ok());
    }
    #[test]
    fn caps_pair_using_both_world_inertia_tensors() {
        let child = Inertia { principal: [0.001,0.1,0.1], world_rotation: [0.0,0.0,0.0,1.0] };
        let parent = Inertia { principal: [0.0005,0.1,0.1], ..child };
        let j = bound_pair([1.0,0.0,0.0],child,Some(parent),0.1).unwrap();
        assert!((j[0]/parent.principal[0] - 0.1).abs() < 1e-6);
        assert!(j[0]/child.principal[0] <= 0.1);
        let turn = std::f32::consts::FRAC_1_SQRT_2;
        let rotated = Inertia { world_rotation: [0.0,0.0,turn,turn], ..child };
        let j = bound_pair([1.0,0.0,0.0],rotated,None,0.1).unwrap();
        assert!((j[0]/child.principal[1] - 0.1).abs() < 1e-5);
        assert!(bound_pair([f32::NAN,0.0,0.0],child,None,0.1).is_err());
        assert!(bound_pair([1.0,0.0,0.0],Inertia { principal:[0.0;3], ..child },None,0.1).is_err());
        assert!(bound_pair([1.0,0.0,0.0],child,None,-1.0).is_err());
    }
}
