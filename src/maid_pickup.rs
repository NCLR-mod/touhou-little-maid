//! Original dropped-item sensor and native navigation adaptation (8a3ac5e9).
use mod_api::*;
use std::{collections::HashMap,sync::Mutex};
use super::{maid_inventory as inv,maid_schedule::Phase};
const SPEED:f64=0.6;
const CHECK:i64=30;
const TIMEOUT:i64=200;
#[derive(Clone,Copy)]
struct Goal{maid:u128,item:EntityRef,item_uuid:u128,last:i64,until:i64,phase:Phase,to:[f64;3]}
static GOALS:Mutex<Option<HashMap<u32,Goal>>>=Mutex::new(None);
pub fn reset(){*GOALS.lock().unwrap_or_else(|e|e.into_inner())=None;}
pub fn forget(id:u32){if let Some(m)=GOALS.lock().unwrap_or_else(|e|e.into_inner()).as_mut(){m.remove(&id);}}
fn prior(id:u32)->Option<Goal>{GOALS.lock().unwrap_or_else(|e|e.into_inner()).as_ref().and_then(|m|m.get(&id)).copied()}
fn remember(id:u32,g:Goal){let mut s=GOALS.lock().unwrap_or_else(|e|e.into_inner());let m=s.get_or_insert_with(HashMap::new);if m.len()<256||m.contains_key(&id){m.insert(id,g);}}
fn sq(a:[f64;3],b:[f64;3])->f64{(0..3).map(|i|(a[i]-b[i]).powi(2)).sum()}
pub(crate) fn in_contact(a:[f64;3],b:[f64;3],r:f64,magnet:bool)->bool{
 let d=sq(a,b);d.is_finite()&&if magnet{(0..3).all(|i|(a[i]-b[i]).abs()<=r)}else{d<=r*r}
}
fn eligible_distance(at:[f64;3],p:[f64;3],home:Option<[f64;3]>)->bool{
 let r=if home.is_some(){16.}else{8.};let center=home.unwrap_or(at);
 sq(at,p)<(r+1.)*(r+1.)&&(p[1]-center[1]).abs()<=4.5&&inv::home_allows(home,p)
}
fn consecutive(last:i64,now:i64,prev:Phase,phase:Phase)->bool{now>=last&&now-last<=10&&prev==phase}
fn candidate(h:&mut dyn ServerHost,l:LevelRef,e:EntityRef,item:EntityRef,at:[f64;3],home:Option<[f64;3]>,data:&StackList<ItemResource>)->Option<[f64;3]>{
 if item.level(h)!=Some(l){return None}
 let pos=item.position(h)?;
 let block=pos.map(|v|v.floor()as i32);
 if !eligible_distance(at,pos,home)||!l.is_loaded(h,block){return None}
 // NCLR entity_is_in_water answers only for players/mobs, not native item
 // entities. Read actual liquid at the drop's position instead; never treat
 // the absent entity-level result as proof that a drop is dry.
 if item.is_in_water(h)==Some(true)||l.fluid_state(h,block).is_none_or(|f|f.fluid.id(h)!="minecraft:empty"){return None}
 if inv::xp_candidate(h,l,e,item){return inv::pickup_visible(h,l,e,item).then_some(pos)}
 if !inv::pickup_items(h,e.id()){return None}
 let stack=inv::pickup_candidate(h,item)?;
 (inv::pickup_fits(h,data,&stack)&&inv::pickup_visible(h,l,e,item)).then_some(pos)
}
/// Core idle-navigation priority: called only after more important work,
/// combat, following, meals and snack visits have declined.
pub fn tick(h:&mut dyn ServerHost,l:LevelRef,e:EntityRef,phase:Phase,home:Option<[f64;3]>)->bool{
 let (Some(uuid),Some(m),Some(now),Some(at))=(e.uuid(h),h.mob(e),l.game_time(h),e.position(h))else{return false};
 let old=prior(e.id()).filter(|g|g.maid==uuid&&consecutive(g.last,now,g.phase,phase));
 let ours=old.is_some()&&m.navigation_speed(h).is_some_and(|s|(s-SPEED).abs()<0.0001);
 if phase==Phase::Rest||!inv::pickup(h,e.id())||e.level(h)!=Some(l)||e.is_passenger(h)!=Some(false)||
   !matches!(e.leash_holder(h),Some(LeashHolder::Unleashed))||!inv::home_allows(home,at)||!at.iter().all(|v|v.is_finite()){
  if ours{m.stop(h);}forget(e.id());return false
 }
 if old.is_none(){forget(e.id());}
 if !ours&&m.is_done(h)!=Some(true){return false}
 let Ok(data)=inv::storage(h,e.id())else{if ours{m.stop(h);}forget(e.id());return false};
 if let Some(g)=old{
  if g.until>=now&&h.entity(g.item.id())==Some(g.item)&&g.item.uuid(h)==Some(g.item_uuid){
   if let Some(to)=candidate(h,l,e,g.item,at,home,&data){
    if in_contact(at,to,1.5,false){
     if ours{m.stop(h);}forget(e.id());return if inv::xp_candidate(h,l,e,g.item){inv::collect_experience(h,e,g.item,1.5,false)}else{inv::collect_dropped(h,e,g.item,1.5,false)}
    }
    if ours&&m.is_done(h)==Some(false)&&sq(to,g.to)<1.0{remember(e.id(),Goal{last:now,..g});return true}
   }
  }
  if ours{m.stop(h);}forget(e.id());
 }
 if (now/10+i64::from(e.id())).rem_euclid(CHECK/10)!=0{return false}
 let r=if home.is_some(){16.}else{8.};let p=home.unwrap_or(at);
 let Some(es)=l.entities_in(h,[p[0]-r,p[1]-4.5,p[2]-r],[p[0]+r,p[1]+4.5,p[2]+r])else{return false};
 let mut near:Vec<_>=es.into_iter().filter_map(|i|{
  if h.item_entity(i).is_none()&&!i.kind(h).is_some_and(|k|matches!(k.id(h).as_str(),"minecraft:experience_orb"|"minecraft:arrow"|"minecraft:spectral_arrow")){return None}
  let to=i.position(h)?;let d=sq(at,to);
  d.is_finite().then_some((i,d))
 }).collect();
 near.sort_by(|a,b|a.1.total_cmp(&b.1));
 let mut attempts=0;
 for (item,_) in near.into_iter().take(48){
  let Some(to)=candidate(h,l,e,item,at,home,&data)else{continue};
  if in_contact(at,to,1.5,false){return if inv::xp_candidate(h,l,e,item){inv::collect_experience(h,e,item,1.5,false)}else{inv::collect_dropped(h,e,item,1.5,false)}}
  let Some(item_uuid)=item.uuid(h)else{continue};
  attempts+=1;
  if m.move_to(h,to,SPEED){
   remember(e.id(),Goal{maid:uuid,item,item_uuid,last:now,until:now.saturating_add(TIMEOUT),phase,to});
   return true
  }
  if attempts>=8{break}
 }
 false
}
#[test]fn original_sensor_limits_and_pickup_contacts(){
 assert!(eligible_distance([0.;3],[8.9,0.,0.],None));assert!(!eligible_distance([0.;3],[9.,0.,0.],None));
 assert!(!eligible_distance([0.;3],[0.,5.,0.],None));
 assert!(eligible_distance([0.;3],[15.,0.,0.],Some([0.;3])));
 assert!(!eligible_distance([0.;3],[16.5,0.,0.],Some([0.;3])));
 assert!(in_contact([0.;3],[1.4,0.,0.],1.5,false));assert!(!in_contact([0.;3],[1.4,1.4,0.],1.5,false));
 assert!(in_contact([0.;3],[5.,5.,0.],6.,true));
 assert!(!in_contact([0.;3],[f64::NAN,0.,0.],6.,true));
 assert!(consecutive(100,110,Phase::Work,Phase::Work));assert!(!consecutive(100,120,Phase::Work,Phase::Work));assert!(!consecutive(100,110,Phase::Work,Phase::Leisure));
}
