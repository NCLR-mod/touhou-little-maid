//! Source 8a3ac5e9 MaidFollowOwnerTask / EntityMaid.teleportToOwner.
//! Navigation has the original 6/10/2 thresholds (default restriction 8).
//! Candidate collision checks use real native world data, never load chunks.
use mod_api::*;
use std::{collections::HashMap,sync::Mutex};
static FOLLOW:Mutex<Option<HashMap<u32,(u128,u128)>>>=Mutex::new(None);
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
struct RideLink{maid:u128,owner:u128,vehicle:u128,last_shared:i64}
static RIDES:Mutex<Option<HashMap<u32,RideLink>>>=Mutex::new(None);
fn capacity(kind:&str)->Option<usize>{
 let name=kind.strip_prefix("minecraft:")?;
 if name.contains("chest"){return None}
 if name=="boat"||name.ends_with("_boat")||name=="bamboo_raft"{Some(2)}
 else if name=="camel"||name=="camel_husk"{Some(2)}
 else if name=="happy_ghast"{Some(4)}
 else{None}
}
fn ride_link(id:u32)->Option<RideLink>{RIDES.lock().unwrap_or_else(|e|e.into_inner()).as_ref().and_then(|m|m.get(&id)).copied()}
pub fn forget_ride(id:u32){if let Some(m)=RIDES.lock().unwrap_or_else(|e|e.into_inner()).as_mut(){m.remove(&id);}}
fn save_ride(id:u32,link:RideLink){let mut g=RIDES.lock().unwrap_or_else(|e|e.into_inner());let m=g.get_or_insert_with(HashMap::new);if m.len()>=256&&!m.contains_key(&id){m.clear();}m.insert(id,link);}
fn in_range(a:[f64;3],b:[f64;3])->bool{
 a.iter().chain(b.iter()).all(|n|n.is_finite())&&(0..3).map(|i|(a[i]-b[i]).powi(2)).sum::<f64>()<9.
}
fn valid_dismount(link:RideLink,maid:u128,owner:u128,vehicle:u128,now:i64,near:bool)->bool{
 link.maid==maid&&link.owner==owner&&link.vehicle==vehicle&&near&&now>=link.last_shared&&now.saturating_sub(link.last_shared)<60
}
/// Original MaidFollowOwnerVehicleTask: owner-controlled passenger vehicle,
/// native non-forced admission, then a 60-tick dismount window. Only known
/// vanilla multi-seat vehicles are considered and arbitrary chairs are never
/// dismounted. This transient state cannot transfer ownership of a mount.
pub fn vehicle_tick(h:&mut dyn ServerHost,l:LevelRef,e:EntityRef,owner:u128)->bool{
 let id=e.id();
 if !super::maid_inventory::rideable(h,id)||!matches!(e.leash_holder(h),Some(LeashHolder::Unleashed))||
    h.living(e).is_none_or(|v|v.is_sleeping(h)!=Some(false)){forget_ride(id);return false}
 let (Some(maid),Some(mob),Some(now))=(e.uuid(h),h.mob(e),l.game_time(h))else{return false};
 let Some(p)=h.player(owner).filter(|p|p.level(h)==Some(l)&&e.level(h)==Some(l)&&p.is_spectator(h)==Some(false)&&
        h.living(p.entity()).is_some_and(|v|v.alive(h)==Some(true)))else{forget_ride(id);return false};
 let own=p.entity();let current=e.vehicle(h);let owner_vehicle=own.vehicle(h);
 if let Some(v)=owner_vehicle.filter(|v|v.level(h)==Some(l)&&v.controlling_passenger(h).map(|a|a.entity())==Some(own)){
  let Some(cap)=v.kind(h).and_then(|k|capacity(&k.id(h)))else{forget_ride(id);return false};
  let Some(vu)=v.uuid(h)else{return false};
  let link=RideLink{maid,owner,vehicle:vu,last_shared:now};
  if current==Some(v){save_ride(id,link);forget(id);mob.stop(h);return true}
  if current.is_some()||e.is_passenger(h)!=Some(false){forget_ride(id);return false}
  let Some(ps)=v.passengers(h)else{return false};
  if !ps.contains(&own)||ps.len()>=cap{forget_ride(id);return false}
  let (Some(at),Some(to))=(e.position(h),v.position(h))else{return false};
  if !at.iter().chain(to.iter()).all(|n|n.is_finite()){return false}
  if in_range(at,to){
   // Recheck the real owner and seat before a normal native boarding attempt.
   if v.controlling_passenger(h).map(|a|a.entity())==Some(own)&&v.passengers(h).is_some_and(|ps|ps.contains(&own)&&ps.len()<cap)&&
         e.start_riding(h,v,false)&&e.vehicle(h)==Some(v){save_ride(id,link);forget(id);mob.stop(h);return true}
   return false
  }
  // Preserve source movement speed and avoid forcing chunk loading.
  mob.move_to(h,to,0.5);forget(id);true
 }else{
  let Some(v)=current else{forget_ride(id);return false};
  let Some(link)=ride_link(id)else{return false};
  let Some(vu)=v.uuid(h)else{forget_ride(id);return false};
  if link.maid!=maid||link.owner!=owner||link.vehicle!=vu||v.level(h)!=Some(l)||now<link.last_shared||now.saturating_sub(link.last_shared)>=60{
   forget_ride(id);return false
  }
  if owner_vehicle.is_some(){return true}
  let near=e.position(h).zip(own.position(h)).is_some_and(|(a,b)|in_range(a,b));
  if valid_dismount(link,maid,owner,vu,now,near)&&e.stop_riding(h){forget_ride(id);forget(id);mob.stop(h);}
  true
 }
}
#[test]fn source_vehicle_limits_and_scoped_dismount(){
 assert_eq!(capacity("minecraft:oak_boat"),Some(2));assert_eq!(capacity("minecraft:bamboo_raft"),Some(2));
 assert_eq!(capacity("minecraft:camel"),Some(2));assert_eq!(capacity("minecraft:happy_ghast"),Some(4));
 for id in ["minecraft:oak_chest_boat","minecraft:minecart","minecraft:horse","touhou_little_maid:chair"]{assert_eq!(capacity(id),None)}
 assert!(in_range([0.;3],[2.9,0.,0.]));assert!(!in_range([0.;3],[3.,0.,0.]));
 let a=RideLink{maid:1,owner:2,vehicle:3,last_shared:100};
 assert!(valid_dismount(a,1,2,3,159,true));assert!(!valid_dismount(a,1,2,3,160,true));
 for (m,o,v,t,n) in [(2,2,3,110,true),(1,3,3,110,true),(1,2,4,110,true),(1,2,3,99,true),(1,2,3,110,false)]{assert!(!valid_dismount(a,m,o,v,t,n));}
}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
enum Action{Idle,Stop,Walk,Teleport}
fn choose(d2:f64,following:bool,rescue:bool)->Action{
 if !d2.is_finite(){return Action::Stop}
 if rescue||d2>=100.{Action::Teleport}
 else if d2>=36.||following&&d2>4.{Action::Walk}
 else if following{Action::Stop}else{Action::Idle}
}
fn near_owner(owner:[f64;3],p:[i32;3])->bool{
 (p[0] as f64-owner[0]).abs()<2.&&(p[2] as f64-owner[2]).abs()<2.
}
fn overlap(a:[[f64;3];2],b:[[f64;3];2])->bool{
 (0..3).all(|i|a[0][i]<b[1][i]&&a[1][i]>b[0][i])
}
fn within_border(bb:[[f64;3];2],border:[f64;4])->bool{
 bb[0][0]>=border[0]&&bb[0][2]>=border[1]&&bb[1][0]<=border[2]&&bb[1][2]<=border[3]
}
fn dangerous(id:&str)->bool{
 matches!(id,"minecraft:lava"|"minecraft:fire"|"minecraft:soul_fire"|"minecraft:cactus"|"minecraft:magma_block"|"minecraft:campfire"|"minecraft:soul_campfire"|"minecraft:sweet_berry_bush"|"minecraft:powder_snow"|"minecraft:wither_rose"|"minecraft:pointed_dripstone"|"minecraft:nether_portal"|"minecraft:end_portal"|"minecraft:end_gateway"|
 "create:mechanical_saw"|"create:crushing_wheel"|"create:crushing_wheel_controller"|"the_bumblezone:heavy_air"|"the_bumblezone:windy_air"|"farmersdelight:stove"|"twilightforest:hedge"|"twilightforest:fiery_block"|"twilightforest:knightmetal_block"|"alexscaves:primal_magma"|"mekanismgenerators:fusion_reactor_frame"|"mekanism:sps_casing"|"createaddition:barbed_wire"|"immersiveengineering:razor_wire"|"irons_spellbooks:brazier"|"irons_spellbooks:brazier_soul"|"mob_grinding_utils:spikes"|"mob_grinding_utils:saw")
}
fn safe_block(h:&dyn Host,l:LevelRef,p:[i32;3])->bool{
 l.is_loaded(h,p)&&l.block(h,p).is_some_and(|b|!dangerous(&b.id(h))&&
 h.block_in_tag(b,"touhou_little_maid:maid_avoid_block")!=Some(true)&&h.block_in_tag(b,"touhou_little_maid:maid_snack_stand_block")!=Some(true))
}
pub(crate) fn destination(h:&dyn ServerHost,l:LevelRef,e:EntityRef,owner:[f64;3],p:[i32;3],allow_water:bool)->Option<[f64;3]>{
 if near_owner(owner,p){return None}
 safe_destination(h,l,e,p,allow_water)
}
pub(crate) fn safe_destination(h:&dyn ServerHost,l:LevelRef,e:EntityRef,p:[i32;3],allow_water:bool)->Option<[f64;3]>{
 let at=e.position(h)?;let bb=e.bounding_box(h)?;
 let to=[p[0]as f64+0.5,p[1]as f64,p[2]as f64+0.5];
 let bb=bb.map(|v|std::array::from_fn(|i|v[i]-at[i]+to[i]));
 if !bb.iter().flatten().all(|n|n.is_finite())||!within_border(bb,l.world_border(h)?){return None}
 let low=bb[0].map(|v|v.floor()as i32);let high=bb[1].map(|v|(v-0.000001).floor()as i32);
 if (0..3).any(|i|high[i]<low[i]||high[i].saturating_sub(low[i])>3){return None}
 let feet=l.fluid_state(h,p)?.fluid.id(h);
 let water=allow_water&&h.fluid_in_tag(&feet,"minecraft:water")==Some(true);
 let floor=[p[0],p[1].saturating_sub(1),p[2]];
 if !safe_block(h,l,floor)||(!water&&l.block_face_sturdy(h,floor,BlockFace::Up,SupportType::Full)!=Some(true)){return None}
 for x in low[0]..=high[0]{for y in low[1]..=high[1]{for z in low[2]..=high[2]{
  let q=[x,y,z];if !safe_block(h,l,q){return None}
  let f=l.fluid_state(h,q)?.fluid.id(h);
  if f!="minecraft:empty"&&!(allow_water&&h.fluid_in_tag(&f,"minecraft:water")==Some(true)){return None}
 }}}
 if l.has_collisions(h,[bb[0][0],bb[0][1],bb[0][2],bb[1][0],bb[1][1],bb[1][2]])!=Some(false){return None}
 for other in l.entities_in(h,bb[0],bb[1])?{
  if other.id()!=e.id()&&overlap(bb,other.bounding_box(h)?){return None}
 }
 Some(to)
}
pub fn forget(id:u32){if let Some(m)=FOLLOW.lock().unwrap_or_else(|e|e.into_inner()).as_mut(){m.remove(&id);}}
fn marked(id:u32,maid:u128,owner:u128)->bool{FOLLOW.lock().unwrap_or_else(|e|e.into_inner()).as_ref().and_then(|m|m.get(&id)).copied()==Some((maid,owner))}
fn mark(id:u32,maid:u128,owner:u128){let mut g=FOLLOW.lock().unwrap_or_else(|e|e.into_inner());let m=g.get_or_insert_with(HashMap::new);if m.len()>=256&&!m.contains_key(&id){m.clear();}m.insert(id,(maid,owner));}
fn low_air(h:&mut dyn ServerHost,e:EntityRef)->bool{
 if e.is_under_water(h)!=Some(true)||e.air_supply(h).is_none_or(|v|v>=100){return false}
 if super::maid_inventory::has_bauble(h,e.id(),"touhou_little_maid:drown_protect_bauble"){return false}
 if h.effect_key("minecraft:water_breathing").and_then(|k|h.living(e)?.effect(h,k)).is_some(){return false}
 true
}
/// Only this core behavior runs before idle work acquisition. Manual orders,
/// current combat, schedule/home anchors and existing menus take precedence.
pub fn tick(h:&mut dyn ServerHost,l:LevelRef,e:EntityRef,owner:u128)->bool{
 let Some(m)=h.mob(e)else{return false};let Some(uuid)=e.uuid(h)else{return false};
 let following=marked(e.id(),uuid,owner);
 let Some(p)=h.player(owner).filter(|p|p.level(h)==Some(l)&&e.level(h)==Some(l)&&
     p.is_spectator(h)==Some(false)&&h.living(p.entity()).is_some_and(|v|v.alive(h)==Some(true)))else{
  forget(e.id());if following{m.stop(h);}return false
 };
 if e.is_passenger(h)!=Some(false)||!matches!(e.leash_holder(h),Some(LeashHolder::Unleashed))||
    h.living(e).is_none_or(|v|v.is_sleeping(h)!=Some(false)){
  forget(e.id());return false
 }
 let (Some(at),Some(to))=(e.position(h),p.entity().position(h))else{return false};
 if !at.iter().chain(to.iter()).all(|n|n.is_finite()){forget(e.id());return false}
 let low=low_air(h,e);let wet=p.entity().is_under_water(h);
 // The original refuses to lead a breath-seeking maid deeper underwater.
 if low&&wet!=Some(false){forget(e.id());if following{m.stop(h);}return false}
 let action=choose((0..3).map(|i|(at[i]-to[i]).powi(2)).sum(),following,low&&wet==Some(false));
 match action{
  Action::Idle=>{forget(e.id());false},
  Action::Stop=>{forget(e.id());m.stop(h);true},
  Action::Walk=>{mark(e.id(),uuid,owner);m.move_to(h,to,0.5);true},
  Action::Teleport=>{
   let base=to.map(|v|v.floor()as i32);
   // Source uses ten attempts, x/z +/-3, y +/-1.
   let candidates=l.with_random(h,|r| (0..10).filter_map(|_|Some([r.next_int_bound(7).ok()? as i32-3,r.next_int_bound(3).ok()? as i32-1,r.next_int_bound(7).ok()? as i32-3])).collect::<Vec<_>>()).unwrap_or_default();
   for d in candidates{
    let q=std::array::from_fn(|i|base[i].saturating_add(d[i]));
    if let Some(dest)=destination(h,l,e,to,q,wet==Some(true)&&!low){
     if e.teleport_to(h,dest,None){let _=e.reset_fall_distance(h);m.stop(h);let _=m.set_target(h,None);forget(e.id());return true}
    }
   }
   // If all candidates are unsafe, retain walking rather than teleporting into a wall.
   mark(e.id(),uuid,owner);m.move_to(h,to,0.5);true
  }
 }
}
#[test]fn source_follow_thresholds_and_stop_distance(){
 assert_eq!(choose(35.99,false,false),Action::Idle);assert_eq!(choose(36.,false,false),Action::Walk);
 assert_eq!(choose(99.99,false,false),Action::Walk);assert_eq!(choose(100.,false,false),Action::Teleport);
 assert_eq!(choose(5.,true,false),Action::Walk);assert_eq!(choose(4.,true,false),Action::Stop);
 assert_eq!(choose(1.,false,true),Action::Teleport);assert_eq!(choose(f64::NAN,true,false),Action::Stop);
}
#[test]fn safe_teleport_geometry_and_hazards(){
 assert!(near_owner([0.5,64.,0.5],[1,64,1]));assert!(!near_owner([0.5,64.,0.5],[-2,64,0]));
 assert!(dangerous("minecraft:magma_block"));assert!(dangerous("create:mechanical_saw"));assert!(!dangerous("minecraft:stone"));
 let a=[[0.,0.,0.],[1.,2.,1.]];assert!(overlap(a,[[0.5,1.,0.5],[1.5,3.,1.5]]));assert!(!overlap(a,[[1.,0.,0.],[2.,2.,1.]]));
 assert!(within_border(a,[0.,0.,1.,1.]));assert!(!within_border(a,[0.,0.,0.9,1.]));
}


// Original 8a3ac5e9 MaidBegTask and default MaidTemptationItem=cake.
// The real owner only, visible within six blocks; walk at 0.6 until
// strictly inside two blocks, then keep looking. No food transfer or favor
// changes; the owner's item stack is never consumed by temptation.
static BEG:Mutex<Option<HashMap<u32,(u128,u128)>>>=Mutex::new(None);
pub fn forget_beg(id:u32){
 if let Some(m)=BEG.lock().unwrap_or_else(|e|e.into_inner()).as_mut(){m.remove(&id);}
}
pub fn reset_beg(){BEG.lock().unwrap_or_else(|e|e.into_inner()).take();}
// Other AI tasks own navigation after interruption; clear only our visual
// and bookkeeping, unlike stop_beg which stops the former walk.
pub fn cancel_beg(h:&mut dyn ServerHost,e:EntityRef){
 let old=BEG.lock().unwrap_or_else(|e|e.into_inner()).as_mut().and_then(|m|m.remove(&e.id()));
 if old.is_some(){super::rig::beg_pose(h,e,false);}
}
pub fn stop_beg(h:&mut dyn ServerHost,e:EntityRef){
 let old=BEG.lock().unwrap_or_else(|e|e.into_inner()).as_mut().and_then(|m|m.remove(&e.id()));
 if old.is_some(){super::rig::beg_pose(h,e,false);}
 if old.is_some_and(|(maid,_)|e.uuid(h)==Some(maid)){if let Some(m)=h.mob(e){m.stop(h);}}
}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
enum BegAction{None,Walk,Look}
fn beg_action(d2:f64,cake:bool,visible:bool,restricted:bool)->BegAction{
 if !d2.is_finite()||d2<0.||d2>=36.||!cake||!visible||!restricted{return BegAction::None}
 if d2<4.{BegAction::Look}else{BegAction::Walk}
}
pub fn beg_tick(h:&mut dyn ServerHost,l:LevelRef,e:EntityRef,owner:u128,home:Option<[f64;3]>,anchor:Option<[f64;3]>)->bool{
 let candidate=(||{
  let (Some(mob),Some(maid),Some(at))=(h.mob(e),e.uuid(h),e.position(h))else{return None};
  if e.level(h)!=Some(l)||e.is_passenger(h)!=Some(false)||!matches!(e.leash_holder(h),Some(LeashHolder::Unleashed))||
      h.living(e).is_none_or(|v|v.alive(h)!=Some(true)||v.is_sleeping(h)!=Some(false))||low_air(h,e){return None}
  // A saved home in another dimension is not an unrestricted owner follow.
  let has_home=super::maid_inventory::HOME.get_existing(h,Holder::Entity(e.id())).ok()?.is_some_and(|d|!d.is_empty());
  if has_home&&super::maid_inventory::home(h,e).is_none(){return None}
  let p=h.player(owner).filter(|p|p.level(h)==Some(l)&&p.is_spectator(h)==Some(false))?;
  let target=p.entity();let living=h.living(target)?;
  if living.alive(h)!=Some(true){return None}
  let to=target.position(h)?;let eyes=target.eye_position(h)?;
  let cake=living.equipment(h,EquipmentSlot::MainHand).is_some_and(|s|s.count()>0&&s.item().id(h)=="minecraft:cake");
  let d2=(0..3).map(|i|(at[i]-to[i]).powi(2)).sum::<f64>();
  let restricted=[home,anchor].into_iter().all(|center|super::maid_inventory::home_allows(center,at)&&super::maid_inventory::home_allows(center,to));
  if beg_action(d2,cake,true,restricted)==BegAction::None{return None}
  let visible=e.eye_position(h).is_some_and(|a|l.line_of_sight(h,a,eyes)==Some(true));
  let action=beg_action(d2,cake,visible,restricted);
  (action!=BegAction::None).then_some((mob,maid,to,eyes,action))
 })();
 let Some((mob,maid,to,eyes,action))=candidate else{stop_beg(h,e);return false};
 {let mut g=BEG.lock().unwrap_or_else(|e|e.into_inner());let m=g.get_or_insert_with(HashMap::new);if m.len()>=256&&!m.contains_key(&e.id()){return false}m.insert(e.id(),(maid,owner));}
 forget(e.id());
 super::rig::beg_pose(h,e,true);
 let _=mob.look_at(h,eyes);
 match action{BegAction::Walk=>{let _=mob.move_to(h,to,0.6);},BegAction::Look=>{mob.stop(h);},BegAction::None=>{}}
 true
}
#[test]fn original_owner_cake_beg_thresholds(){
 assert_eq!(beg_action(35.99,true,true,true),BegAction::Walk);
 assert_eq!(beg_action(36.,true,true,true),BegAction::None);
 assert_eq!(beg_action(4.,true,true,true),BegAction::Walk);
 assert_eq!(beg_action(3.99,true,true,true),BegAction::Look);
 for (cake,visible,restrict) in [(false,true,true),(true,false,true),(true,true,false)]{
  assert_eq!(beg_action(2.,cake,visible,restrict),BegAction::None);
 }
 assert_eq!(beg_action(f64::NAN,true,true,true),BegAction::None);
}
