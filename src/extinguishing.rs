//! Original MaidExtinguishingTask / EntityExtinguishingAgent (8a3ac5e).
//! Native server-side fire removal, damage and durability; bounded logical
//! clouds carry the original 60-tick lifetime without a new persistent ID.
use mod_api::*;
use std::sync::{LazyLock,Mutex,OnceLock,atomic::{AtomicU64,Ordering}};
const TOOL:&str="touhou_little_maid:extinguisher";
const LIFE:i64=60;
const REMOVE_AGE:i64=5;
const MAX:usize=32;
const MAX_TARGETS:usize=64;
#[derive(Clone,Copy,Debug)]
struct Victim{entity:EntityRef,uuid:u128}
#[derive(Clone,Debug)]
struct Cloud{dim:String,pos:[f64;3],born:i64,created:u64,processed:bool,targets:Vec<Victim>,last_tick:Option<i64>}
static CLOUDS:LazyLock<Mutex<Vec<Cloud>>>=LazyLock::new(||Mutex::new(Vec::new()));
static PARTICLE:OnceLock<ParticleKey>=OnceLock::new();
static SERVER_CLOCK:AtomicU64=AtomicU64::new(0);
fn clouds()->std::sync::MutexGuard<'static,Vec<Cloud>>{CLOUDS.lock().unwrap_or_else(|e|e.into_inner())}
pub fn register(r:&mut dyn Registrar){let _=PARTICLE.set(r.particle_key("minecraft:cloud"));}
pub fn reset(){clouds().clear();SERVER_CLOCK.store(0,Ordering::Relaxed);}
// A parked/unloaded dimension might not receive level ticks. Expire its
// transient cloud on the global server clock rather than retaining a slot.
pub fn maintain(){let now=SERVER_CLOCK.fetch_add(1,Ordering::Relaxed).wrapping_add(1);clouds().retain(|c|now.wrapping_sub(c.created)<=LIFE as u64+1);}
fn d2(a:[f64;3],b:[f64;3])->f64{(0..3).map(|i|(a[i]-b[i]).powi(2)).sum()}
fn close(a:[f64;3],b:[f64;3])->bool{d2(a,b)<4.}
fn bounds(pos:[f64;3])->([f64;3],[f64;3]){
 ([pos[0]-2.1,pos[1]-1.,pos[2]-2.1],[pos[0]+2.1,pos[1]+1.2,pos[2]+2.1])
}
fn pet_kind(id:&str)->bool{matches!(id,"minecraft:wolf"|"minecraft:cat"|"minecraft:parrot")}
fn active(age:i64)->bool{(1..=LIFE).contains(&age)}
fn remove_now(age:i64,processed:bool)->bool{age>=REMOVE_AGE&&!processed}
fn damage_now(age:i64)->bool{active(age)&&age%5==0}
fn burning(h:&dyn ServerHost,e:EntityRef)->bool{h.living(e).and_then(|l|l.alive(h))==Some(true)&&e.fire_ticks(h).is_some_and(|n|n>0)}
fn tool(h:&dyn ServerHost,m:EntityRef)->Option<ItemStack>{
 h.living(m)?.equipment(h,EquipmentSlot::MainHand).filter(|s|s.count()>0&&s.item().id(h)==TOOL)
}
fn deploy(h:&mut dyn ServerHost,l:LevelRef,maid:EntityRef,pos:[f64;3])->bool{
 if pos.iter().any(|v|!v.is_finite())||maid.level(h)!=Some(l)||h.entity(maid.id())!=Some(maid)||!l.is_loaded(h,pos.map(|x|x.floor()as i32)){return false}
 let Some(dim)=l.dimension().id(h)else{return false};let Some(born)=l.game_time(h)else{return false};
 if clouds().len()>=MAX{return false}
 let Some(stack)=tool(h,maid)else{return false};let Some(living)=h.living(maid)else{return false};
 let Ok(next)=stack.hurt_and_break(h,l,1,None)else{return false};
 // A damage hook may have replaced the actual selected stack. Do not
 // overwrite it, and do not create any cloud unless the debit succeeded.
 if living.equipment(h,EquipmentSlot::MainHand).as_ref()!=Some(&stack){return false}
 if next.as_ref()!=Some(&stack)&&living.set_equipment(h,EquipmentSlot::MainHand,next)!=Ok(true){return false}
 clouds().push(Cloud{dim,pos,born,created:SERVER_CLOCK.load(Ordering::Relaxed),processed:false,targets:vec![],last_tick:None});
 super::rig::attack(h,maid);true
}
/// Vanilla TamableAnimal includes wolf/cat/parrot, tame or untamed. The
/// original looks in the maid's bounding box expanded XZ2/Y1.
fn burning_pet(h:&dyn ServerHost,l:LevelRef,maid:EntityRef)->bool{
 let Some(bb)=maid.bounding_box(h)else{return false};
 let lo=[bb[0][0]-2.,bb[0][1]-1.,bb[0][2]-2.];
 let hi=[bb[1][0]+2.,bb[1][1]+1.,bb[1][2]+2.];
 l.entities_in(h,lo,hi).is_some_and(|es|es.into_iter().take(MAX_TARGETS).any(|e|e!=maid&&e.level(h)==Some(l)&&e.kind(h).is_some_and(|k|pet_kind(&k.id(h)))&&burning(h,e)))
}
pub fn rescue(h:&mut dyn ServerHost,l:LevelRef,maid:EntityRef,owner:u128,home:Option<[f64;3]>)->bool{
 if tool(h,maid).is_none(){return false}
 let Some(at)=maid.position(h)else{return false};
 let mut acted=false;
 // The owner's rescue comes first. While walking, self/pet rescue remains
 // independent, as in the original three conditional branches.
 if let Some(player)=h.player(owner){
  let target=player.entity();
  if target.level(h)==Some(l)&&burning(h,target)&&player.is_spectator(h)==Some(false){
   if let Some(to)=target.position(h).filter(|p|super::maid_inventory::home_allows(home,*p)){
    if close(at,to){
     if let Some(mob)=h.mob(maid){mob.stop(h);}
     acted|=deploy(h,l,maid,to);
    }else if let Some(mob)=h.mob(maid){let _=mob.move_to(h,to,0.6);acted=true;}
   }
  }
 }
 if burning(h,maid){acted|=deploy(h,l,maid,at);}
 if tool(h,maid).is_some()&&burning_pet(h,l,maid){acted|=deploy(h,l,maid,at);}
 acted
}
fn fire_immune_monster(h:&dyn ServerHost,e:EntityRef)->bool{
 e.fire_immune(h)==Some(true)&&e.kind(h).is_some_and(|k|k.category(h)==Some(MobCategory::Monster))
 &&h.living(e).and_then(|l|l.alive(h))==Some(true)
}
fn remove_fire(h:&mut dyn ServerHost,l:LevelRef,c:&Cloud)->Vec<Victim>{
 let p=c.pos.map(|x|x.floor()as i32);
 for dy in -1..=1{for dz in -2..=2{for dx in -2..=2{
  let q=[p[0]+dx,p[1]+dy,p[2]+dz];
  if l.is_loaded(h,q)&&l.block(h,q).is_some_and(|b|b.id(h)=="minecraft:fire"){
   let _=l.destroy_block(h,q,false,None,false);
  }
 }}}
 let (lo,hi)=bounds(c.pos);
 let mut targets=Vec::new();
 if let Some(es)=l.entities_in(h,lo,hi){for e in es.into_iter().take(MAX_TARGETS){
  if e.level(h)!=Some(l)||h.living(e).and_then(|v|v.alive(h))!=Some(true){continue}
  let _=e.extinguish_fire(h);
  if fire_immune_monster(h,e){if let Some(uuid)=e.uuid(h){targets.push(Victim{entity:e,uuid});}}
 }}
 targets
}
pub fn tick(h:&mut dyn ServerHost,l:LevelRef){
 let Some(dim)=l.dimension().id(h)else{return};let Some(now)=l.game_time(h)else{return};
 // Remove this level's work list before running callbacks. New clouds
 // created recursively are not lost, and no native host call holds a lock.
 let mut owned=Vec::new();{
  let mut all=clouds();let mut i=0;
  while i<all.len(){if all[i].dim==dim{owned.push(all.swap_remove(i));}else{i+=1;}}
 }
 let mut keep=Vec::new();
 for mut c in owned{
  let age=now.saturating_sub(c.born);if now<c.born||age>LIFE{continue}
  if c.last_tick==Some(now)||!l.is_loaded(h,c.pos.map(|x|x.floor()as i32)){keep.push(c);continue}
  c.last_tick=Some(now);
  if remove_now(age,c.processed){c.targets=remove_fire(h,l,&c);c.processed=true;}
  if damage_now(age){
   c.targets.retain(|v|h.entity(v.entity.id())==Some(v.entity)&&v.entity.uuid(h)==Some(v.uuid)&&v.entity.level(h)==Some(l)&&h.living(v.entity).and_then(|m|m.alive(h))==Some(true));
   for v in &c.targets{if fire_immune_monster(h,v.entity){let _=v.entity.hurt(h,"minecraft:magic",2.,None,None);}}
  }
  if active(age){
   if let Some(k)=PARTICLE.get().copied(){let _=l.send_particles(h,&ParticleOptions::simple(k),None,c.pos,[0.65,0.25,0.65],0.1,4);}
   let _=l.play_sound(h,"minecraft:block.wool.place",c.pos,SoundSource::Neutral,(2.-1.8*age as f32/LIFE as f32).max(0.2),0.1);
  }
  keep.push(c);
 }
 let mut all=clouds();let room=MAX.saturating_sub(all.len());all.extend(keep.into_iter().take(room));
}
#[test]fn original_ages_and_rescue_bounds(){
 assert!(!active(0));assert!(active(1));assert!(active(60));assert!(!active(61));
 assert!(!remove_now(4,false));assert!(remove_now(5,false));assert!(!remove_now(5,true));
 assert_eq!((0..=61).filter(|&i|damage_now(i)).collect::<Vec<_>>(),(1..=12).map(|i|i*5).collect::<Vec<_>>());
 assert!(close([0.,0.,0.],[1.99,0.,0.]));assert!(!close([0.,0.,0.],[2.,0.,0.]));
 assert_eq!(bounds([0.,0.,0.]),([-2.1,-1.,-2.1],[2.1,1.2,2.1]));
 assert!(pet_kind("minecraft:wolf")&&pet_kind("minecraft:cat")&&pet_kind("minecraft:parrot"));assert!(!pet_kind("minecraft:pig"));
}