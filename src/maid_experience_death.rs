//! Preserve the maid's accumulated experience until true native death.
use mod_api::*;
use std::{collections::HashMap,sync::Mutex};
use super::maid_inventory as inv;
#[derive(Clone)]struct Pending{uuid:u128,dim:String,pos:[f64;3],tick:i64,kind:String,xp:i32,handled:bool}
static PENDING:Mutex<Option<HashMap<u32,Pending>>>=Mutex::new(None);
pub fn reset(){*PENDING.lock().unwrap_or_else(|p|p.into_inner())=None;}
pub fn prune(h:&dyn ServerHost,l:LevelRef){let Some(now)=l.game_time(h)else{return};if let Some(map)=PENDING.lock().unwrap_or_else(|p|p.into_inner()).as_mut(){map.retain(|_,p|p.dim!=l.dimension_id()||(now>=p.tick&&now-p.tick<=2));}}
pub fn capture(h:&mut dyn ServerHost,e:EntityRef,damage:&str){
 let Some(xp)=inv::experience(h,e.id())else{return};
 let (Some(uuid),Some(level),Some(pos))=(e.uuid(h),e.level(h),e.position(h))else{return};
 let Some(tick)=level.game_time(h)else{return};
 if !pos.iter().all(|v|v.is_finite())||!matches!(level.game_rule(h,"minecraft:mob_drops"),Ok(Some(GameRuleValue::Bool(true)))){return}
 let mut lock=PENDING.lock().unwrap_or_else(|p|p.into_inner());let map=lock.get_or_insert_with(HashMap::new);
 if map.len()<256||map.contains_key(&e.id()){map.insert(e.id(),Pending{uuid,dim:level.dimension_id().to_string(),pos,tick,kind:damage.to_owned(),xp,handled:false});}
}
pub fn native_drop(h:&mut dyn ServerHost,event:&mut LivingExperienceDropEvent<'_>){
 let p=PENDING.lock().unwrap_or_else(|p|p.into_inner()).as_ref().and_then(|m|m.get(&event.entity)).cloned();
 let Some(p)=p else{return};
 let Some(level)=h.level(&p.dim)else{return};
 if level.game_time(h).is_none_or(|n|n<p.tick||n-p.tick>2){return}
 if h.entity(event.entity).is_some_and(|e|e.uuid(h)!=Some(p.uuid)){return}
 let mut lock=PENDING.lock().unwrap_or_else(|p|p.into_inner());
 if let Some(row)=lock.as_mut().and_then(|m|m.get_mut(&event.entity)){
  if row.uuid==p.uuid&&row.tick==p.tick{event.amount=p.xp;row.handled=true;}
 }
}
pub fn finish(h:&mut dyn ServerHost,event:&LivingDeathPostEvent<'_>){
 let Some(p)=PENDING.lock().unwrap_or_else(|p|p.into_inner()).as_mut().and_then(|m|m.remove(&event.entity))else{return};
 if event.damage_type!=p.kind||p.xp<=0||p.handled{return}
 let Some(level)=h.level(&p.dim)else{return};
 if level.game_time(h).is_none_or(|n|n<p.tick||n-p.tick>2)||
    !matches!(level.game_rule(h,"minecraft:mob_drops"),Ok(Some(GameRuleValue::Bool(true)))){return}
 if let Some(e)=h.entity(event.entity){if e.uuid(h)!=Some(p.uuid)||e.is_alive(h)!=Some(false){return}}
 // Native template has no always-drop XP override. For a confirmed death
 // whose native XP hook did not run, return the exact stored XP once.
 // Sculk receives template XP before that hook; current API cannot route
 // custom reward through the sculk catalyst, so this is an explicit
 // orb fallback rather than claiming exact catalyst parity.
 let _=level.award_experience(h,p.pos[0],p.pos[1],p.pos[2],p.xp as u32);
}
