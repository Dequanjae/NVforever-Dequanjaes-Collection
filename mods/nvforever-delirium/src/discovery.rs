//! Bounded nearby-NPC selection, independent of host imports.
#[derive(Clone, Copy)]
pub struct Candidate {
    pub actor: u32,
    pub distance: f32,
    pub eligible: bool,
}

/// Keep existing eligible actors first to avoid ownership churn, then fill by distance.
pub fn select(candidates: &[Candidate], current: &[u32], player: u32, radius: f32, limit: usize) -> Vec<u32> {
    if !radius.is_finite() || radius <= 0.0 { return Vec::new(); }
    let mut valid: Vec<_> = candidates.iter().filter(|c| c.actor != 0 && c.actor != player && c.eligible
        && c.distance.is_finite() && c.distance >= 0.0 && c.distance <= radius).collect();
    valid.sort_by(|a,b| a.distance.total_cmp(&b.distance).then(a.actor.cmp(&b.actor)));
    let mut selected = Vec::new();
    for actor in current.iter().copied().chain(valid.iter().map(|c| c.actor)) {
        if selected.len() >= limit { break; }
        if !selected.contains(&actor) && valid.iter().any(|c| c.actor == actor) { selected.push(actor); }
    }
    selected
}
