//! Source 8a3ac5e9 MaidFollowOwnerTask / EntityMaid.teleportToOwner.
//! Navigation has the original 6/10/2 thresholds (default restriction 8).
//! Candidate collision checks use real native world data, never load chunks.
use mod_api::*;
use std::{collections::HashMap,sync::Mutex};
static FOLLOW:Mutex<Option<HashMap<u32,(u128,u128)>>>=Mutex::new(None);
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
fn destination(h:&dyn ServerHost,l:LevelRef,e:EntityRef,owner:[f64;3],p:[i32;3],allow_water:bool)->Option<[f64;3]>{
 if near_owner(owner,p){return None}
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

