//! Source-inspired bow/crossbow combat brain, with per-maid charge phases.
//! The original 1.20 MaidShootTargetTask and MaidCrossbowAttack are the timing
//! reference. The NCLR scheduler retains real ammunition until an authorized
//! projectile launch and never grants an extra native crossbow shot.
use mod_api::*;
use std::collections::{HashMap,HashSet,VecDeque};
use std::sync::{LazyLock,Mutex};
use crate::{maid_inventory as inv,range,rig};

const LOS_GRACE:i64=60;
const MAX_TARGET_CHECKS:usize=128;
const MAX_ACTIVE:usize=128;
const MAX_PER_LEVEL_TICK:usize=32;
const MAX_QUERIES_PER_LEVEL_TICK:u8=4;
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
enum Phase{Idle,Drawing{start:i64,end:i64},Charged{until:i64},Cooldown{until:i64,shot:bool}}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]enum Step{Wait,Begin,Ready,Fire,Cancel}
fn duration(mode:usize,quick:u32)->i64 { if mode==7{return 30} (if mode==4{20i64}else{25i64}-5*i64::from(quick.min(5))).max(1) }
fn crossbow_delay(seed:u64)->i64 {20+((seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407)>>32)%20)as i64}
fn next_step(phase:Phase,mode:usize,now:i64,visible:bool,last_seen:i64)->Step{
 if now.saturating_sub(last_seen)>LOS_GRACE{return Step::Cancel}
 match phase{
  Phase::Idle=>Step::Begin,
  Phase::Drawing{end,..}if now>=end=>if mode==5 {Step::Ready}else if visible{Step::Fire}else{Step::Wait},
  Phase::Charged{until}if now>=until&&visible=>Step::Fire,
  Phase::Cooldown{until,..}if now>=until=>Step::Begin,
  _=>Step::Wait,
 }
}
fn aim_code(phase:Phase,now:i64)->u8{
 match phase{Phase::Drawing{start,end}=>{let total=(end-start).max(1);((now-start).clamp(0,total)*8/total+1)as u8},Phase::Charged{..}=>9,Phase::Cooldown{until,shot:true}if until>=now=>10,_=>0}
}
fn range_for(mode:usize,_rocket:bool)->f64{if matches!(mode,4|7){48.}else{64.}}
fn cooldown(mode:usize)->i64{match mode{7=>20,4=>2,_=>1}}
fn pose_for(mode:usize,phase:Phase,now:i64)->u8{if mode==7&&matches!(phase,Phase::Cooldown{until,shot:true} if until.saturating_sub(now)<16){0}else{aim_code(phase,now)}}
fn distance2(a:[f64;3],b:[f64;3])->f64{(0..3).map(|i|(a[i]-b[i]).powi(2)).sum()}
fn visible(h:&dyn ServerHost,level:LevelRef,a:EntityRef,b:EntityRef)->bool{
 let(Some(a),Some(b))=(a.eye_position(h),b.eye_position(h))else{return false};
 level.line_of_sight(h,a,b)==Some(true)||level.clip(h,a,b,ClipBlock::Collider,ClipFluid::None).is_some_and(|v|v.miss)
}
fn enemy(h:&dyn ServerHost,e:EntityRef)->bool{
 let Some(kind)=e.kind(h)else{return false};let id=kind.id(h);
 id!=crate::MAID&&id!="minecraft:player"&&id!="mekanism:robit"&&(kind.category(h)==Some(MobCategory::Monster)||h.entity_type_is_enemy(&id)||crate::hostile(&id))&&h.living(e).and_then(|l|l.alive(h))==Some(true)
}
fn target_info(h:&dyn ServerHost,level:LevelRef,maid:EntityRef,t:EntityRef,range:f64)->Option<([f64;3],f64)>{
 if t==maid||h.entity(t.id())!=Some(t)||t.level(h)!=Some(level)||!enemy(h,t){return None}
 let a=maid.position(h)?;let b=t.position(h)?;let d=distance2(a,b);if d.is_finite()&&d<=range*range{Some((b,d))}else{None}
}
#[derive(Clone,Debug,PartialEq,Eq)]struct Weapon{item:String,quick:u32,rocket:bool,enchants:Vec<(String,u32)>}
fn weapon(h:&dyn ServerHost,e:EntityRef,mode:usize)->Option<Weapon>{
 let l=h.living(e)?;let s=l.equipment(h,EquipmentSlot::MainHand)?;let item=s.item().id(h);
 if item!=match mode{4=>"minecraft:bow",5=>"minecraft:crossbow",7=>"minecraft:trident",_=>return None}{return None}
 let mut enchants:Vec<_>=s.enchantments().into_iter().map(|(i,n)|(i.to_string(),n as u32)).collect();enchants.sort();
 let quick=enchants.iter().find(|(i,_)|i=="minecraft:quick_charge").map_or(0,|(_,v)|*v);
 let rocket=mode==5&&l.equipment(h,EquipmentSlot::OffHand).is_some_and(|s|s.item().id(h)=="minecraft:firework_rocket");
 Some(Weapon{item,quick,rocket,enchants})
}
#[derive(Clone)]struct Brain{
 maid:EntityRef,uuid:u128,dim:String,owner:u128,mode:usize,weapon:Weapon,target:EntityRef,
 phase:Phase,last_seen:i64,visible:bool,last_tick:i64,last_engage:i64,pose:u8,
 clockwise:bool,backwards:bool,strafe_at:i64,
}
static BRAINS:LazyLock<Mutex<HashMap<u32,Brain>>>=LazyLock::new(||Mutex::new(HashMap::new()));
fn lock()->std::sync::MutexGuard<'static,HashMap<u32,Brain>>{BRAINS.lock().unwrap_or_else(|e|e.into_inner())}
static QUERY_BUDGET:LazyLock<Mutex<HashMap<String,(i64,u8)>>>=LazyLock::new(||Mutex::new(HashMap::new()));
#[derive(Default)]struct FairScan{time:i64,used:u8,queue:VecDeque<(u32,i64)>}
static SCAN_QUEUE:LazyLock<Mutex<HashMap<String,FairScan>>>=LazyLock::new(||Mutex::new(HashMap::new()));
pub fn reset(){lock().clear();QUERY_BUDGET.lock().unwrap_or_else(|e|e.into_inner()).clear();SCAN_QUEUE.lock().unwrap_or_else(|e|e.into_inner()).clear();}
fn claim_fair(state:&mut FairScan,id:u32,now:i64)->bool{
 if state.time!=now{state.time=now;state.used=0;}
 state.queue.retain(|(_,last)|now.saturating_sub(*last)<=30);
 if let Some((_,t))=state.queue.iter_mut().find(|(i,_)|*i==id){*t=now;}else if state.queue.len()<MAX_ACTIVE*2{state.queue.push_back((id,now));}
 // Reserve no more than two maids per work slice (at most two queries each).
 if state.used>=MAX_QUERIES_PER_LEVEL_TICK/2||state.queue.front().is_none_or(|(i,_)|*i!=id){return false}
 state.queue.pop_front();state.used+=1;true
}
fn scheduled_scan(dim:&str,id:u32,now:i64)->bool{claim_fair(SCAN_QUEUE.lock().unwrap_or_else(|e|e.into_inner()).entry(dim.to_owned()).or_default(),id,now)}
fn claim_in(budgets:&mut HashMap<String,(i64,u8)>,dim:&str,now:i64)->bool{
 let slot=budgets.entry(dim.to_owned()).or_insert((now,0));if slot.0!=now{*slot=(now,0)}
 if slot.1>=MAX_QUERIES_PER_LEVEL_TICK{return false}slot.1+=1;true
}
fn claim_query(dim:&str,now:i64)->bool{claim_in(&mut QUERY_BUDGET.lock().unwrap_or_else(|e|e.into_inner()),dim,now)}
pub fn has_active()->bool{!lock().is_empty()}
// A logical per-maid draw is synchronized to the custom Taisho rig. We do not
// use the engine hand-use slot: releasing that slot after a third-party item
// swap can run the new item's release hook or charge a second crossbow.
fn pose(h:&mut dyn ServerHost,b:&mut Brain,code:u8){if b.pose!=code{b.pose=code;rig::aim(h,b.maid,b.mode as u8,code);}}
fn cleanup(h:&mut dyn ServerHost,b:&mut Brain){
 if h.entity(b.maid.id())==Some(b.maid){rig::aim(h,b.maid,0,0);if let Some(m)=h.mob(b.maid){let _=m.stop(h);let _=m.set_target(h,None);}}
}
pub fn cancel(h:&mut dyn ServerHost,e:EntityRef){let old=lock().remove(&e.id());if let Some(mut b)=old{if b.maid==e{cleanup(h,&mut b);}}}
pub fn leave(h:&mut dyn ServerHost,id:u32){let old=lock().remove(&id);if let Some(mut b)=old{cleanup(h,&mut b)}}
pub fn join(h:&mut dyn ServerHost,e:EntityRef){lock().remove(&e.id());rig::aim(h,e,0,0);}

// Prefer the nearby 16-block query; farther queries are staggered across maids
// and scan at most 128 returned loaded entities, not every entity every tick.
// Rotating the starting point avoids permanently skipping a dense late entry.
fn find_in(h:&dyn ServerHost,level:LevelRef,maid:EntityRef,dim:&str,r:f64,now:i64)->Option<(EntityRef,bool)>{
 if !claim_query(dim,now){return None}
 let p=maid.position(h)?;let all=level.entities_in(h,p.map(|v|v-r),p.map(|v|v+r))?;
 if all.is_empty(){return None}let start=((now as usize/20).wrapping_mul(MAX_TARGET_CHECKS).wrapping_add(maid.id()as usize))%all.len();
 let mut options:Vec<_>=(0..all.len().min(MAX_TARGET_CHECKS)).filter_map(|i|{let e=all[(start+i)%all.len()];target_info(h,level,maid,e,r).map(|(_,d)|(e,d))}).collect();
 options.sort_by(|a,b|a.1.total_cmp(&b.1));
 // Original IRangedAttackTask chooses a visible enemy, not a hidden
 // entity behind arbitrary walls. Once acquired, losing sight briefly is
 // handled by the 60-tick grace and pathing instead of a new blind shot.
 for (e,_) in options.iter().take(12){if visible(h,level,maid,*e){return Some((*e,true))}}
 None
}
fn seed(id:u32,t:i64)->u64{(t as u64).wrapping_mul(131).wrapping_add(u64::from(id).wrapping_mul(7919))}
fn safe_strafe(h:&dyn ServerHost,level:LevelRef,to:[f64;3])->bool{
 let p=to.map(|v|v.floor()as i32);if !level.is_loaded(h,p){return false}
 let [x,y,z]=to;
 // Native collision shapes, not just a non-air block (grass, torches and
 // liquids are not solid ground). Never step into an unloaded/blocked tile.
 level.has_collisions(h,[x-0.22,y+0.05,z-0.22,x+0.22,y+1.65,z+0.22])==Some(false)
 &&level.has_collisions(h,[x-0.20,y-0.20,z-0.20,x+0.20,y+0.03,z+0.20])==Some(true)
 &&level.block(h,[p[0],p[1]-1,p[2]]).is_some_and(|b|!matches!(b.id(h).as_str(),"minecraft:water"|"minecraft:lava"|"minecraft:fire"|"minecraft:soul_fire"|"minecraft:magma_block"|"minecraft:cactus"))
}
fn look(h:&mut dyn ServerHost,b:&Brain,at:[f64;3])->Option<[f64;3]>{
 let eye=b.maid.eye_position(h)?;let target=b.target.eye_position(h).unwrap_or(at);let d=[target[0]-eye[0],target[1]-eye[1],target[2]-eye[2]];
 if let Some(m)=h.mob(b.maid){let _=m.look_at(h,target);}
 let _=b.maid.set_rotation(h,(-d[0].atan2(d[2])).to_degrees()as f32,(-d[1].atan2(d[0].hypot(d[2]).max(0.001))).to_degrees()as f32);Some(d)
}
fn move_and_look(h:&mut dyn ServerHost,level:LevelRef,b:&mut Brain,now:i64,at:[f64;3],d2:f64){
 let Some(m)=h.mob(b.maid)else{return};let Some(p)=b.maid.position(h)else{return};
 let Some([dx,_,dz])=look(h,b,at)else{return};
 let d=d2.sqrt();let r=range_for(b.mode,b.weapon.rocket);let home=inv::home(h,b.maid);
 // The original ranged walk task approaches if outside the useful distance or
 // unable to see, but never abandons the owner's assigned work area.
 let owner_near=h.player(b.owner).and_then(|p|{if p.level(h)==Some(level){p.entity().position(h)}else{None}});
 let origin=home.or(owner_near);let target_in_work=origin.is_none_or(|o|distance2(o,at)<=196.);
 let default_projectile_range=if b.mode==4{15.}else if b.mode==7{48.}else{8.};
 let danger=b.mode==7&&crate::tridents::unsafe_channeling(h,level,b.maid,b.target);
 let owner_relative=origin.map(|o|distance2(o,at).sqrt()).unwrap_or(d);
 if !danger&&(!b.visible||(owner_relative>4.&&owner_relative<14.&&d>default_projectile_range*0.5)) {
   if target_in_work&&inv::home_allows(home,at){let _=m.move_to(h,at,0.6);}else{let _=m.stop(h);}return
 }
 if d>r{let _=m.stop(h);return}
 if now>=b.strafe_at{
   let r=seed(b.maid.id(),now);if (r>>8)%10<3{b.clockwise=!b.clockwise}if (r>>19)%10<3{b.backwards=!b.backwards}b.strafe_at=now.saturating_add(if b.mode==7{10}else{20});
 }
 if danger{b.backwards=true}else if d>default_projectile_range*0.5{b.backwards=false}else if d<default_projectile_range*0.2{b.backwards=true}
 if home.is_none()&&owner_near.is_some_and(|o|distance2(o,p)>=256.){let _=m.stop(h);return}
 let horizontal=dx.hypot(dz);if horizontal<0.05{let _=m.stop(h);return}
 let forward=if b.backwards{-0.65}else{0.65};let side=if b.clockwise{0.85}else{-0.85};
 let to=[p[0]+(dx*forward-dz*side)/horizontal,p[1],p[2]+(dz*forward+dx*side)/horizontal];
 if inv::home_allows(home,to)&&owner_near.is_none_or(|o|distance2(o,to)<=256.||home.is_some())&&safe_strafe(h,level,to){let _=m.move_to(h,to,0.6);}else{let _=m.stop(h);}
}
/// Called from the existing 10-tick maid work scheduler. It owns target
/// acquisition/navigation, while charge timing is driven by the every-tick hook.
pub fn engage(h:&mut dyn ServerHost,level:LevelRef,maid:EntityRef,owner:u128,mode:usize)->bool{
 let (Some(now),Some(dim),Some(uuid),Some(w))=(level.game_time(h),level.dimension().id(h),maid.uuid(h),weapon(h,maid,mode))else{cancel(h,maid);return false};
 let existing=lock().remove(&maid.id());let mut brain=None;
 if let Some(mut b)=existing{
  if b.maid==maid&&b.uuid==uuid&&b.dim==dim&&b.owner==owner&&b.mode==mode&&b.weapon==w&&b.last_tick<=now&&now.saturating_sub(b.last_seen)<=LOS_GRACE&&target_info(h,level,maid,b.target,range_for(mode,w.rocket)).is_some(){brain=Some(b)}else{cleanup(h,&mut b)}
 }
 if brain.is_none(){
  if lock().len()>=MAX_ACTIVE{return false}
  let r=range_for(mode,w.rocket);
  // Official IRangedAttackTask prefers the maid's last attacker if it is
  // still attackable and visible, before querying nearby living entities.
  let attacker=h.living(maid).and_then(|l|l.last_attacker(h)).filter(|&e|target_info(h,level,maid,e,r).is_some()&&visible(h,level,maid,e)).map(|e|(e,true));
  let found=if attacker.is_some(){attacker}else if scheduled_scan(&dim,maid.id(),now){find_in(h,level,maid,&dim,r.min(16.),now).or_else(||if r>16.{find_in(h,level,maid,&dim,r,now)}else{None})}else{None};
  let Some((target,seen))=found else{return false};
  brain=Some(Brain{maid,uuid,dim,owner,mode,weapon:w,target,phase:Phase::Idle,last_seen:now,visible:seen,last_tick:now,last_engage:now,pose:0,clockwise:maid.id()%2==0,backwards:false,strafe_at:now.saturating_add(if mode==7{10}else{20})});
 }
 let mut b=brain.unwrap();let Some((at,d))=target_info(h,level,maid,b.target,range_for(mode,b.weapon.rocket))else{cleanup(h,&mut b);return false};
 b.last_engage=now;b.visible=visible(h,level,maid,b.target);if b.visible{b.last_seen=now}
 move_and_look(h,level,&mut b,now,at,d);
 lock().insert(maid.id(),b);true
}
/// Actual timing: each level tick, only preselected active ranged sessions.
/// The menu/WAIT/hurt state is checked before any launch. A stale or changed
/// weapon/target never consumes an item for the wrong action.
pub fn tick(h:&mut dyn ServerHost,level:LevelRef,blocked:&HashSet<u32>,fx:Option<ParticleKey>){
 let(Some(now),Some(dim))=(level.game_time(h),level.dimension().id(h))else{return};
 let mut ids:Vec<_>=lock().iter().filter(|(_,b)|b.dim==dim).map(|(&id,_)|id).collect();
 if ids.len()>MAX_PER_LEVEL_TICK{ids.sort_unstable();let start=(now as usize).wrapping_mul(MAX_PER_LEVEL_TICK)%ids.len();ids.rotate_left(start);ids.truncate(MAX_PER_LEVEL_TICK);}
 for id in ids{
  let Some(mut b)=lock().remove(&id)else{continue};
  if h.entity(id)!=Some(b.maid)||b.maid.uuid(h)!=Some(b.uuid)||b.maid.level(h)!=Some(level)||h.living(b.maid).and_then(|l|l.alive(h))!=Some(true)||now<b.last_tick||now.saturating_sub(b.last_engage)>15||blocked.contains(&id)||crate::waiting(h,id)||inv::standing(h,id)||inv::work_mode(h,id)!=b.mode||crate::owner_id(h,id)!=Some(b.owner){cleanup(h,&mut b);continue}
  if weapon(h,b.maid,b.mode).as_ref()!=Some(&b.weapon){cleanup(h,&mut b);continue}
  let Some((at,d))=target_info(h,level,b.maid,b.target,range_for(b.mode,b.weapon.rocket))else{cleanup(h,&mut b);continue};
  if now==b.last_tick{lock().insert(id,b);continue}b.last_tick=now;
  // LOS sample every 5 ticks; threshold/actual launch always rechecks it.
  let due=matches!(b.phase,Phase::Drawing{end,..} if now>=end)||matches!(b.phase,Phase::Charged{until} if now>=until);
  if now%5==0||due{
    b.visible=visible(h,level,b.maid,b.target);if b.visible{b.last_seen=now}
    let _=look(h,&b,at);
  }
  match next_step(b.phase,b.mode,now,b.visible,b.last_seen){
   Step::Cancel=>{cleanup(h,&mut b);continue;}
   Step::Wait=>{},
   Step::Begin=>{
     if inv::favor_level(inv::favor(h,id))<crate::maid_work::required_level(b.mode)||!range::ready(h,b.maid,b.mode){cleanup(h,&mut b);continue}
     let end=now.saturating_add(duration(b.mode,b.weapon.quick));b.phase=Phase::Drawing{start:now,end};
     // Charge state is logical and drives the synchronized rigid-arm pose;
     // native use/release is not called, preventing independent ammo release.
     if b.mode==5{let _=b.maid.play_sound(h,"minecraft:item.crossbow.loading_start",0.6,1.);}
   }
   Step::Ready=>{b.phase=Phase::Charged{until:now.saturating_add(crossbow_delay(seed(id,now)))};let _=b.maid.play_sound(h,"minecraft:item.crossbow.loading_end",0.6,1.);}
   Step::Fire=>{
     // Recheck supplies and actual LOS/hostility right before the transaction.
     if inv::favor_level(inv::favor(h,id))<crate::maid_work::required_level(b.mode){cleanup(h,&mut b);continue}
     if b.mode==7&&crate::tridents::unsafe_channeling(h,level,b.maid,b.target){pose(h,&mut b,9);lock().insert(id,b);continue}
     let origin=b.maid.position(h).unwrap_or(at);let ok=range::ready(h,b.maid,b.mode)&&visible(h,level,b.maid,b.target)&&range::fire_now(h,level,b.maid,b.mode,origin,&[(b.target,at,d)],fx);
     b.phase=Phase::Cooldown{until:now.saturating_add(if ok{cooldown(b.mode)}else{10}),shot:ok};
     pose(h,&mut b,if ok{10}else{0});
     if let Some(w)=weapon(h,b.maid,b.mode){b.weapon=w}else{cleanup(h,&mut b);continue}
   }
  }
  let code=pose_for(b.mode,b.phase,now);pose(h,&mut b,code);lock().insert(id,b);
 }
}

#[cfg(test)]mod tests{
 use super::*;
 #[test]fn bow_charge_not_global_and_respects_visibility(){let phase=Phase::Drawing{start:103,end:123};assert_eq!(next_step(phase,4,122,true,122),Step::Wait);assert_eq!(next_step(phase,4,123,false,122),Step::Wait);assert_eq!(next_step(phase,4,125,true,125),Step::Fire);assert_eq!(next_step(phase,4,183,false,122),Step::Cancel);assert_eq!(duration(4,0),20);assert_eq!(duration(4,2),10);assert_eq!(duration(4,5),1);}
 #[test]fn crossbow_requires_charge_and_delayed_ready(){let charge=Phase::Drawing{start:23,end:48};assert_eq!(duration(5,0),25);assert_eq!(duration(5,3),10);assert_eq!(next_step(charge,5,47,true,47),Step::Wait);assert_eq!(next_step(charge,5,48,true,48),Step::Ready);let delay=crossbow_delay(123);assert!((20..=39).contains(&delay));let p=Phase::Charged{until:48+delay};assert_eq!(next_step(p,5,47+delay,true,47+delay),Step::Wait);assert_eq!(next_step(p,5,48+delay,false,47+delay),Step::Wait);assert_eq!(next_step(p,5,48+delay,true,48+delay),Step::Fire);}
 #[test]fn fair_queue_does_not_starve_same_slice_maids(){let mut s=FairScan::default();let mut served=HashSet::new();for now in [10,20,30,40]{for id in 0..8{if claim_fair(&mut s,id,now){served.insert(id);}}}assert_eq!(served.len(),8);assert!(!claim_fair(&mut s,9,40));}
 #[test]fn query_budget_and_no_fake_release_on_refused_shot(){let mut budgets=HashMap::new();for _ in 0..MAX_QUERIES_PER_LEVEL_TICK{assert!(claim_in(&mut budgets,"A",20));}assert!(!claim_in(&mut budgets,"A",20));assert!(claim_in(&mut budgets,"B",20));assert!(claim_in(&mut budgets,"A",30));assert_eq!(aim_code(Phase::Cooldown{until:31,shot:false},30),0);assert_eq!(aim_code(Phase::Cooldown{until:31,shot:true},30),10);}
 #[test]fn per_maid_pose_and_range(){let p=Phase::Drawing{start:3,end:23};assert_eq!(aim_code(p,3),1);assert_eq!(aim_code(p,23),9);assert_eq!(aim_code(Phase::Charged{until:42},35),9);assert_eq!(aim_code(Phase::Idle,35),0);assert_eq!(range_for(4,false),48.);assert_eq!(range_for(5,false),64.);assert_eq!(range_for(5,true),64.);}
}

#[test]fn trident_uses_original_draw_cooldown_and_range(){
 let p=Phase::Drawing{start:100,end:130};
 assert_eq!(duration(7,5),30);assert_eq!(range_for(7,false),48.);assert_eq!(cooldown(7),20);
 assert_eq!(next_step(p,7,129,true,129),Step::Wait);assert_eq!(next_step(p,7,130,true,130),Step::Fire);
 assert_eq!(next_step(p,7,130,false,124),Step::Wait);assert_eq!(next_step(p,7,185,false,124),Step::Cancel);
 let c=Phase::Cooldown{until:150,shot:true};assert_eq!(pose_for(7,c,130),10);assert_eq!(pose_for(7,c,135),0);
 assert_eq!(next_step(c,7,149,true,149),Step::Wait);assert_eq!(next_step(c,7,150,true,150),Step::Begin);
}
