#[path = "../src/discovery.rs"] mod discovery;
use discovery::{Candidate, select};
fn npc(actor:u32, distance:f32)->Candidate { Candidate{actor,distance,eligible:true} }
#[test] fn eligibility_dedup_distance_and_cap() {
    let mut dead=npc(5,1.); dead.eligible=false;
    assert_eq!(select(&[npc(0,0.),npc(0x14,0.),npc(2,5.),npc(1,5.),npc(1,5.),dead,npc(6,f32::NAN),npc(7,11.)],&[],0x14,10.,2),vec![1,2]);
}
#[test] fn preserve_existing_and_drop_missing_or_ineligible() {
    assert_eq!(select(&[npc(1,1.),npc(2,9.),npc(3,2.)],&[2,9],0x14,10.,2),vec![2,1]);
    assert!(select(&[],&[2],0x14,10.,4).is_empty());
}
#[test] fn invalid_radius_and_zero_budget_never_claim() {
    assert!(select(&[npc(1,1.)],&[],0x14,f32::INFINITY,4).is_empty());
    assert!(select(&[npc(1,1.)],&[],0x14,10.,0).is_empty());
}
