//! Original 8a3ac5e9 MaidHostilesSensor / MaidPanicTask / MaidRunAwayTask.
//! Only visible creepers within eight blocks are the source sensor's threat.
//! Keep native pathfinding, explicit orders, restriction anchors and live identity.
use mod_api::*;
use std::{collections::HashMap,sync::Mutex};
use super::{maid_follow,maid_inventory as inv,maid_schedule};
const SPEED:f64=0.7;
#[derive(Clone,Copy)]
struct Flight{maid:u128,threat:u128,goal:Option<[f64;3]>}
static FLIGHT:Mutex<Option<HashMap<u32,Flight>>>=Mutex::new(None);
pub fn forget(id:u32){if let Some(m)=FLIGHT.lock().unwrap_or_else(|e|e.into_inner()).as_mut(){m.remove(&id);}}
pub fn active_ids()->Vec<u32>{FLIGHT.lock().unwrap_or_else(|e|e.into_inner()).as_ref().map(|m|m.keys().copied().collect()).unwrap_or_default()}
pub fn reset(){*FLIGHT.lock().unwrap_or_else(|e|e.into_inner())=None;}
fn old(id:u32)->Option<Flight>{FLIGHT.lock().unwrap_or_else(|e|e.into_inner()).as_ref().and_then(|m|m.get(&id)).copied()}
fn remember(id:u32,f:Flight){let mut g=FLIGHT.lock().unwrap_or_else(|e|e.into_inner());let m=g.get_or_insert_with(HashMap::new);if m.len()>=256&&!m.contains_key(&id){m.clear();}m.insert(id,f);}
fn allowed(work:usize,attack:bool)->bool{!attack&&!matches!(work,3..=7|20|23)}
fn sq(a:[f64;3],b:[f64;3])->f64{(0..3).map(|i|(a[i]-b[i]).powi(2)).sum()}
fn source_threat(kind:&str,d2:f64,visible:bool)->bool{kind=="minecraft:creeper"&&visible&&d2.is_finite()&&d2<64.}
fn away(at:[f64;3],threat:[f64;3],to:[f64;3])->bool{
 let dot=(0..3).map(|i|(to[i]-at[i])*(threat[i]-at[i])).sum::<f64>();
 dot<0.&&sq(to,threat)>sq(at,threat)&&sq(to,at)>1.
}
pub fn stop(h:&mut dyn ServerHost,e:EntityRef){
 let prior=old(e.id());forget(e.id());
 if prior.is_some_and(|f|e.uuid(h)==Some(f.maid)&&f.goal.is_some()){
  if let Some(m)=h.mob(e){if m.navigation_speed(h).is_some_and(|s|(s-SPEED).abs()<0.0001){let _=m.stop(h);}}
 }
}
/// Return true only while the original visible-hostile activity is active.
/// The ordinary hurt pause already handles damage without a visible creeper;
/// there is no invented hostile for the source's HURT_BY-only case.
pub fn tick(h:&mut dyn ServerHost,l:LevelRef,e:EntityRef,work:usize,attack:bool,restriction:Option<[f64;3]>)->bool{
 let Some(m)=h.mob(e)else{forget(e.id());return false};
 if !allowed(work,attack)||e.level(h)!=Some(l)||e.is_passenger(h)!=Some(false)||
    !matches!(e.leash_holder(h),Some(LeashHolder::Unleashed)){stop(h,e);return false}
 let (Some(uuid),Some(at))=(e.uuid(h),e.position(h))else{stop(h,e);return false};
 if !at.iter().all(|v|v.is_finite()){stop(h,e);return false}
 let Some(near)=l.entities_in(h,at.map(|v|v-8.),at.map(|v|v+8.))else{stop(h,e);return false};
 let mut nearest:Option<(u128,[f64;3],f64)>=None;
 for other in near{
  if other==e||other.level(h)!=Some(l)||other.kind(h).is_none_or(|k|k.id(h)!="minecraft:creeper")||
     h.living(other).is_none_or(|v|v.alive(h)!=Some(true)){continue}
  let (Some(t),Some(pos))=(other.uuid(h),other.position(h))else{continue};
  let d=sq(at,pos);
  if source_threat("minecraft:creeper",d,super::combat_visible(h,l,e,other))&&nearest.is_none_or(|(_,_,best)|d<best){nearest=Some((t,pos,d));}
 }
 let Some((threat,pos,_))=nearest else{stop(h,e);return false};
 let prior=old(e.id()).filter(|f|f.maid==uuid&&f.threat==threat);
 maid_schedule::wake(h,e);
 maid_follow::forget_beg(e.id());maid_follow::forget(e.id());maid_follow::forget_ride(e.id());
 let _=m.set_target(h,None);
 if let Some(to)=prior.and_then(|f|f.goal){
  if away(at,pos,to)&&inv::home_allows(restriction,to)&&m.is_done(h)==Some(false)&&m.navigation_speed(h).is_some_and(|s|(s-SPEED).abs()<0.0001){return true}
 }
 let _=m.stop(h);
 // Source tries ten LandRandomPos samples, horizontal restriction radius,
 // vertical range seven. Use native loaded/collision checks and PathNavigation.
 let radius=if restriction.is_some(){16}else{8};
 let base=at.map(|v|v.floor()as i32);
 let samples=l.with_random(h,|rng|(0..10).filter_map(|_|Some([
  rng.next_int_bound(radius*2+1).ok()? as i32-radius,
  rng.next_int_bound(15).ok()? as i32-7,
  rng.next_int_bound(radius*2+1).ok()? as i32-radius])).collect::<Vec<_>>()).unwrap_or_default();
 for d in samples{
  let p=std::array::from_fn(|i|base[i].saturating_add(d[i]));
  let to=[p[0]as f64+0.5,p[1]as f64,p[2]as f64+0.5];
  if !away(at,pos,to)||!inv::home_allows(restriction,to){continue}
  if let Some(to)=maid_follow::destination(h,l,e,pos,p,false){
   if m.move_to(h,to,SPEED){remember(e.id(),Flight{maid:uuid,threat,goal:Some(to)});return true}
  }
 }
 // No safe native path: do not abandon panic and walk towards the creeper.
 remember(e.id(),Flight{maid:uuid,threat,goal:None});true
}
#[test]fn original_creeper_sensor_and_task_exclusions(){
 assert!(source_threat("minecraft:creeper",63.99,true));
 for (k,d,v) in [("minecraft:creeper",64.,true),("minecraft:creeper",1.,false),("minecraft:zombie",1.,true),("minecraft:creeper",f64::NAN,true)]{assert!(!source_threat(k,d,v));}
 for w in [3,4,5,6,7,20,23]{assert!(!allowed(w,false));}
 assert!(allowed(0,false));assert!(allowed(8,false));assert!(!allowed(8,true));
}
#[test]fn escape_heads_away_without_leaving_anchor(){
 assert!(away([0.;3],[3.,0.,0.],[-4.,0.,1.]));
 assert!(!away([0.;3],[3.,0.,0.],[2.,0.,0.]));
 assert!(!away([0.;3],[3.,0.,0.],[0.,0.,4.]));
 assert!(inv::home_allows(Some([0.;3]),[-10.,0.,0.]));
 assert!(!inv::home_allows(Some([0.;3]),[-17.,0.,0.]));
}

