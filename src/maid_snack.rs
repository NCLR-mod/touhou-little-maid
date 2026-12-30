//! Source MaidStealEdibleMoveBlockTask / MaidStealEdibleUseTask / CakeEdible.
//! Only a real snack stand authorizes cake interaction. Use native navigation
//! and recheck the actual block, range, ray and item before any mutation.
use mod_api::*;
use super::{maid_inventory as inv,maid_schedule::Phase,maid_work as work};
use std::{collections::HashMap,sync::{Mutex,OnceLock}};
static ITEM_PARTICLE:OnceLock<ParticleKey>=OnceLock::new();
pub fn register(r:&mut dyn Registrar){let _=ITEM_PARTICLE.set(r.particle_key("minecraft:item"));}
const CAKE:&str="minecraft:cake";
const STAND:&str="touhou_little_maid:maid_snack_stand_block";
const CHECK:i64=900;
const TIMEOUT:i64=200;
const SPEED:f64=0.5;
#[derive(Clone,Copy,Debug,Eq,PartialEq)]enum Action{Steal,Place}
#[derive(Clone,Copy)]struct Target{pos:[i32;3],action:Action,until:i64}
#[derive(Clone,Copy)]struct Session{
 uuid:u128,owner:u128,level:LevelRef,phase:Phase,
 next:i64,last:i64,last_action:Option<Action>,target:Option<Target>,
}
static SESSIONS:Mutex<Option<HashMap<u32,Session>>>=Mutex::new(None);
pub fn reset(){*SESSIONS.lock().unwrap_or_else(|e|e.into_inner())=None;}
pub fn forget(id:u32){if let Some(m)=SESSIONS.lock().unwrap_or_else(|e|e.into_inner()).as_mut(){m.remove(&id);}}
pub fn interrupt(id:u32){if let Some(s)=SESSIONS.lock().unwrap_or_else(|e|e.into_inner()).as_mut().and_then(|m|m.get_mut(&id)){s.target=None;}}
fn next_action(last:Option<Action>,cake:bool)->Action{
 if last==Some(Action::Steal)&&cake{Action::Place}else{Action::Steal}
}
fn next_bite(bites:u8)->Option<Option<u8>>{
 match bites{0..=5=>Some(Some(bites+1)),6=>Some(None),_=>None}
}
fn center(p:[i32;3])->[f64;3]{p.map(|v|v as f64+0.5)}
fn sq(a:[f64;3],b:[f64;3])->f64{(0..3).map(|i|(a[i]-b[i]).powi(2)).sum()}
fn inside_border(h:&dyn Host,l:LevelRef,p:[i32;3])->bool{
 l.world_border(h).is_some_and(|b|p[0] as f64>=b[0]&&p[2] as f64>=b[1]&&p[0] as f64+1.<=b[2]&&p[2] as f64+1.<=b[3])
}
fn stand_below(h:&dyn Host,l:LevelRef,p:[i32;3])->bool{
 let below=[p[0],p[1].saturating_sub(1),p[2]];
 l.is_loaded(h,below)&&l.block(h,below).is_some_and(|b|{
  b.id(h)==super::snack_cabinet::ID||h.block_in_tag(b,STAND)==Some(true)
 })
}
fn cake_state(h:&dyn Host)->Option<BlockState>{h.block_state_id("minecraft:cake[bites=0]")}
fn placeable(h:&dyn ServerHost,l:LevelRef,p:[i32;3])->bool{
 let Some(s)=l.block_state(h,p)else{return false};
 let Some(cake)=cake_state(h)else{return false};
 h.block_states().replaceable(s)==Some(true)
  &&l.fluid_state(h,p).is_some_and(|f|f.fluid.id(h)=="minecraft:empty")
  &&h.block_entity(l,p).is_none()
  &&l.block_face_sturdy(h,[p[0],p[1].saturating_sub(1),p[2]],BlockFace::Up,SupportType::Full)==Some(true)
  &&l.is_unobstructed(h,p,cake)==Ok(true)
}
fn bites(h:&dyn Host,s:BlockState)->Option<u8>{
 if s.block().id(h)!=CAKE{return None}
 s.property(&h.block_states(),"bites").ok().flatten()?.parse::<u8>().ok().filter(|n|*n<=6)
}
fn valid(h:&dyn ServerHost,l:LevelRef,p:[i32;3],action:Action,home:Option<[f64;3]>)->bool{
 if !l.is_loaded(h,p)||!stand_below(h,l,p)||!inside_border(h,l,p)||!inv::home_allows(home,center(p)){return false}
 match action{
  Action::Steal=>l.block_state(h,p).and_then(|s|bites(h,s)).is_some(),
  Action::Place=>placeable(h,l,p),
 }
}
fn in_reach(h:&dyn Host,l:LevelRef,at:[f64;3],p:[i32;3])->bool{
 sq(at,center(p))<=4.&&work::reachable(h,l,[at[0],at[1]+1.3,at[2]],p)
}
fn find(h:&dyn ServerHost,l:LevelRef,at:[f64;3],action:Action,home:Option<[f64;3]>)->Vec<[i32;3]>{
 // Source horizontal max 5; scan five height levels as a bounded native
 // adaptation, only already loaded cells. Staggered 900-tick search below.
 let q=at.map(|v|v.floor() as i32);let mut out=Vec::new();
 for y in -2i32..=2{for x in -5i32..=5{for z in -5i32..=5{
  let p=[q[0].saturating_add(x),q[1].saturating_add(y),q[2].saturating_add(z)];
  if valid(h,l,p,action,home){out.push(p)}
 }}}
 out.sort_by(|a,b|sq(center(*a),at).total_cmp(&sq(center(*b),at)));out.truncate(8);out
}
fn walk_to(h:&mut dyn ServerHost,l:LevelRef,e:EntityRef,m:MobRef,p:[i32;3],at:[f64;3],home:Option<[f64;3]>)->bool{
 let mut q=Vec::new();
 // Source checkPathReach uses the surrounding 3x3x3. The native request
 // must actually accept a safe adjacent feet position; final use additionally
 // requires the real distance and unobstructed ray, not a guessed path result.
 for y in -1i32..=1{for x in -1i32..=1{for z in -1i32..=1{
  let w=[p[0].saturating_add(x),p[1].saturating_add(y),p[2].saturating_add(z)];
  if let Some(to)=super::maid_follow::safe_destination(h,l,e,w,false){
   if inv::home_allows(home,to)&&in_reach(h,l,to,p){q.push(to)}
  }
 }}}
 q.sort_by(|a,b|sq(*a,at).total_cmp(&sq(*b,at)));
 for to in q.into_iter().take(8){if m.move_to(h,to,SPEED){return true}}
 false
}
fn use_target(h:&mut dyn ServerHost,l:LevelRef,e:EntityRef,p:[i32;3],action:Action,home:Option<[f64;3]>)->bool{
 let Some(at)=e.position(h)else{return false};
 if !in_reach(h,l,at,p)||!valid(h,l,p,action,home){return false}
 match action{
  Action::Steal=>{
   let Some(s)=l.block_state(h,p)else{return false};
   let Some(next)=bites(h,s).and_then(next_bite)else{return false};
   if l.block_state(h,p)!=Some(s)||!stand_below(h,l,p){return false}
   let ok=match next{
    Some(n)=>s.with(&h.block_states(),"bites",&n.to_string()).is_ok_and(|state|l.set_block(h,p,state,BlockUpdateFlags::NEIGHBORS|BlockUpdateFlags::CLIENTS)==Ok(true)),
    None=>l.remove_block(h,p,false),
   };
   if !ok{return false}
   if let Some(stack)=h.item_key(&Identifier::parse_namespaced(CAKE).unwrap()).map(ItemStack::of){
    if let Some(key)=ITEM_PARTICLE.get().copied(){let opt=ParticleOptions::item_stack(key,stack);let _=l.send_particles(h,&opt,None,[at[0],at[1]+1.25,at[2]],[0.25,0.15,0.25],0.08,8);}
   }
   let _=e.play_sound(h,"minecraft:entity.generic.eat",1.,1.);
   let _=inv::finish_edible_block(h,e);
  }
  Action::Place=>{
   let Some(state)=cake_state(h)else{return false};
   let Some(d)=work::take_supply(h,e,CAKE)else{return false};
   // Ordinary set_block is not an atomic storage transaction in the SDK.
   // Recheck after withdrawing the exact real item, refund it on refusal.
   if !valid(h,l,p,action,home)||l.set_block(h,p,state,BlockUpdateFlags::NEIGHBORS|BlockUpdateFlags::CLIENTS)!=Ok(true){
    work::refund_supply(h,l,e,p,d);return false
   }
  }
 }
 super::rig::attack(h,e);true
}
fn save(id:u32,s:Session){
 let mut g=SESSIONS.lock().unwrap_or_else(|e|e.into_inner());let m=g.get_or_insert_with(HashMap::new);
 if m.len()<256||m.contains_key(&id){m.insert(id,s);}
}
fn session_for(id:u32,uuid:u128,owner:u128,l:LevelRef,phase:Phase,now:i64)->Option<Session>{
 let mut g=SESSIONS.lock().unwrap_or_else(|e|e.into_inner());let m=g.get_or_insert_with(HashMap::new);
 if let Some(s)=m.get(&id).copied().filter(|v|v.uuid==uuid&&v.owner==owner&&v.level==l&&now>=v.last){return Some(s)}
 // Never repeatedly scan for an entity whose session cannot fit. Stale
 // entries in this level can be reclaimed; live other-level entries remain.
 if m.len()>=256&&!m.contains_key(&id){m.retain(|_,x|x.level!=l||now.saturating_sub(x.last)<1200);if m.len()>=256{return None}}
 let s=Session{uuid,owner,level:l,phase,next:now.saturating_add(i64::from(id%5)*10),last:now,last_action:None,target:None};
 m.insert(id,s);Some(s)
}
fn interrupted(last:i64,now:i64,old:Phase,new:Phase)->bool{old!=new||now.saturating_sub(last)>10}
pub fn tick(h:&mut dyn ServerHost,l:LevelRef,e:EntityRef,owner:u128,phase:Phase,home:Option<[f64;3]>)->bool{
 if phase==Phase::Rest||e.level(h)!=Some(l)||e.is_passenger(h)!=Some(false)||!matches!(e.leash_holder(h),Some(LeashHolder::Unleashed))
  ||h.living(e).is_none_or(|v|v.alive(h)!=Some(true)||v.is_sleeping(h)!=Some(false)){
  interrupt(e.id());return false
 }
 let (Some(uuid),Some(m),Some(now),Some(at))=(e.uuid(h),h.mob(e),l.game_time(h),e.position(h))else{return false};
 if !at.iter().all(|v|v.is_finite())||!inv::home_allows(home,at){interrupt(e.id());return false}
 let Some(mut s)=session_for(e.id(),uuid,owner,l,phase,now)else{return false};
 if interrupted(s.last,now,s.phase,phase){s.target=None;}s.phase=phase;s.last=now;
 if let Some(t)=s.target{
  if now<=t.until&&valid(h,l,t.pos,t.action,home)&&(t.action!=Action::Place||work::supply_ready(h,e,CAKE)){
   if in_reach(h,l,at,t.pos){
    m.stop(h);let _=use_target(h,l,e,t.pos,t.action,home);s.target=None;save(e.id(),s);return true
   }
   if m.is_done(h)==Some(false)&&m.navigation_speed(h).is_some_and(|n|(n-SPEED).abs()<0.0001){save(e.id(),s);return true}
  }
  m.stop(h);s.target=None;
 }
 if now<s.next{save(e.id(),s);return false}
 s.next=now.saturating_add(CHECK);
 let action=next_action(s.last_action,work::supply_ready(h,e,CAKE));s.last_action=Some(action);
 for p in find(h,l,at,action,home){
  if in_reach(h,l,at,p){m.stop(h);let _=use_target(h,l,e,p,action,home);save(e.id(),s);return true}
  if walk_to(h,l,e,m,p,at,home){s.target=Some(Target{pos:p,action,until:now.saturating_add(TIMEOUT)});save(e.id(),s);return true}
 }
 save(e.id(),s);false
}
#[test]fn original_cake_bites_and_alternation(){
 assert_eq!(next_bite(0),Some(Some(1)));assert_eq!(next_bite(5),Some(Some(6)));
 assert_eq!(next_bite(6),Some(None));assert_eq!(next_bite(7),None);
 assert_eq!(next_action(None,true),Action::Steal);
 assert_eq!(next_action(Some(Action::Steal),true),Action::Place);
 assert_eq!(next_action(Some(Action::Place),true),Action::Steal);
 assert_eq!(next_action(Some(Action::Steal),false),Action::Steal);
 assert_eq!(CHECK,900);
}

#[test]fn interrupted_goal_cannot_claim_another_navigation(){
 assert!(!interrupted(100,110,Phase::Work,Phase::Work));
 assert!(interrupted(100,120,Phase::Work,Phase::Work));
 assert!(interrupted(100,110,Phase::Work,Phase::Leisure));
}
