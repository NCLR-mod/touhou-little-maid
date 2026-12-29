//! Native owner-created tridents are not exposed by the pinned NCLR SDK:
//! generic rotational spawning refuses minecraft:trident and summoned
//! tridents are stored on the player-trident path. A real, harmless native
//! trident carries the visible flight; the maid owns its bounded hit sweep.
use mod_api::*;
use std::{collections::HashMap,sync::{LazyLock,Mutex}};
const KIND:&str="minecraft:trident";
const TAG:&str="tlm_maid_trident_v1";
const MAX_FLIGHTS:usize=64;
const LIFETIME:i64=100;
#[derive(Clone)]
struct Flight{uuid:u128,maid:u32,maid_uuid:u128,owner:u128,previous:[f64;3],start:i64,expiry:i64,impaling:u32,channeling:bool}
type Key=(String,u32);
static FLIGHTS:LazyLock<Mutex<HashMap<Key,Flight>>>=LazyLock::new(||Mutex::new(HashMap::new()));
fn flights()->std::sync::MutexGuard<'static,HashMap<Key,Flight>>{FLIGHTS.lock().unwrap_or_else(|e|e.into_inner())}
pub(crate) fn reset(){flights().clear();}
pub(crate) fn hears()->bool{!flights().is_empty()}
fn tagged(h:&dyn ServerHost,e:EntityRef)->bool{e.tags(h).is_some_and(|t|t.iter().any(|s|s==TAG))}
pub(crate) fn join(h:&dyn ServerHost,e:&EntityJoinLevelEvent<'_>)->bool{e.kind==KIND&&e.loaded_from_disk&&h.entity(e.entity).is_some_and(|v|tagged(h,v))}
pub(crate) fn leave(e:&EntityLeaveLevelEvent<'_>){if e.kind==KIND{flights().remove(&(e.dimension.to_owned(),e.entity));}}
pub(crate) fn impact(e:&ProjectileImpactEvent<'_>)->Flow{
 // Native entity impacts are disabled by DealtDamage; defend in depth if
 // an engine path nevertheless emits one. Blocks may stop the harmless carrier.
 if e.kind==KIND&&e.entity.is_some()&&flights().contains_key(&(e.dimension.to_owned(),e.projectile)){Flow::Cancel}else{Flow::Continue}
}
fn distance(a:[f64;3],b:[f64;3])->f64{(0..3).map(|i|(a[i]-b[i]).powi(2)).sum::<f64>().sqrt()}
fn danger(channel:bool,storm:bool,underwater:bool,d:f64)->bool{channel&&storm&&!underwater&&d<6.}
pub(crate) fn unsafe_channeling(h:&dyn ServerHost,level:LevelRef,maid:EntityRef,target:EntityRef)->bool{
 let channel=h.living(maid).and_then(|l|l.equipment(h,EquipmentSlot::MainHand)).is_some_and(|s|super::range::enchant(&s,"minecraft:channeling")>0);
 let d=maid.position(h).zip(target.position(h)).map(|(a,b)|distance(a,b)).unwrap_or(0.);
 danger(channel,level.is_thundering(h).unwrap_or(false),maid.is_under_water(h)==Some(true),d)
}
fn hit_damage(impaling:u32,aquatic:bool)->f32{8.+if aquatic{2.5*impaling.min(255)as f32}else{0.}}
fn owner_nbt(uuid:u128)->Tag{Tag::IntArray(vec![(uuid>>96)as i32,(uuid>>64)as i32,(uuid>>32)as i32,uuid as i32])}
fn launch(h:&mut dyn ServerHost,level:LevelRef,maid:EntityRef,target:EntityRef)->Result<(Key,Flight),()>{
 let living=h.living(maid).ok_or(())?;let weapon=living.equipment(h,EquipmentSlot::MainHand).ok_or(())?;
 if weapon.item().id(h)!=KIND||unsafe_channeling(h,level,maid,target){return Err(())}
 let owner=super::owner_id(h,maid.id()).ok_or(())?;
 if !hostile(h,maid,owner,target){return Err(())}
 let (a,b)=(maid.eye_position(h).ok_or(())?,target.eye_position(h).ok_or(())?);
 let aim=distance(a,b);if !aim.is_finite()||aim<0.01{return Err(())}
 let d=maid.position(h).zip(target.position(h)).map(|(a,b)|distance(a,b)).ok_or(())?;
 if !d.is_finite()||d>48.{return Err(())}
 let (speed,spread)=super::range::arrow_ballistics(7,d);
 let delta=std::array::from_fn::<_,3,_>(|i|(b[i]-a[i])/aim);
 let vel=level.with_random(h,|rng|delta.map(|v|(v+0.0172275*f64::from(spread)*(rng.next_double()-rng.next_double()))*f64::from(speed))).ok_or(())?;
 let maid_uuid=maid.uuid(h).ok_or(())?;
 let now=level.game_time(h).ok_or(())?;let dim=level.dimension().id(h).ok_or(())?;
 let pos=[a[0],a[1]-0.1,a[2]];
 if !level.is_loaded(h,pos.map(|v|v.floor()as i32)){return Err(())}
 let yaw=(-vel[0].atan2(vel[2])).to_degrees()as f32;let pitch=(-vel[1].atan2(vel[0].hypot(vel[2]))).to_degrees()as f32;
 // The original retains the actual trident, removes Loyalty from the thrown
 // copy and prohibits survival pickup. Here the visible copy is inert: no
 // native damage, no returning to the wrong player, no native Channeling or
 // other arbitrary enchantment side effects. Real enchantment levels remain
 // on the equipment and drive the server-owned hit; glint is visual only.
 let mut visible_item=ItemStack::of(weapon.item());
 if !weapon.enchantments().is_empty(){visible_item.set_glint_override(h,Some(true));}
 let mut nbt=Compound::new();
 nbt.insert("item".into(),Tag::Compound(visible_item.to_nbt(h).ok_or(())?));
 nbt.insert("Owner".into(),owner_nbt(maid_uuid));
 nbt.insert("DealtDamage".into(),Tag::Byte(1));
 nbt.insert("pickup".into(),Tag::Byte(0));
 nbt.insert("NoGravity".into(),Tag::Byte(1));
 nbt.insert("Motion".into(),Tag::List(vel.into_iter().map(|v|Tag::Double(v.to_bits())).collect()));
 nbt.insert("Rotation".into(),Tag::List(vec![Tag::Float(yaw.to_bits()),Tag::Float(pitch.to_bits())]));
 nbt.insert("Tags".into(),Tag::List(vec![Tag::String(TAG.into())]));
 let id=h.summon(&dim,KIND,pos,nbt).ok_or(())?;let e=h.entity(id).ok_or(())?;
 let uuid=e.uuid(h).ok_or(())?;
 if !e.set_saved(h,false)||!e.set_no_gravity(h,true)||!e.set_velocity(h,vel)||!tagged(h,e){return Err(())}
 // Debit actual equipment exactly once using native durability/Unbreaking.
 let next=weapon.hurt_and_break(h,level,1,None).map_err(|_|())?;
 if living.set_equipment(h,EquipmentSlot::MainHand,next)!=Ok(true){return Err(())}
 Ok(((dim,id),Flight{uuid,maid:maid.id(),maid_uuid,owner,previous:pos,start:now,expiry:now.saturating_add(LIFETIME),impaling:super::range::enchant(&weapon,"minecraft:impaling"),channeling:super::range::enchant(&weapon,"minecraft:channeling")>0}))
}
pub(crate) fn fire(h:&mut dyn ServerHost,level:LevelRef,maid:EntityRef,target:EntityRef)->bool{
 if flights().len()>=MAX_FLIGHTS{return false}
 let Ok((key,f))=h.transaction(|h,_|launch(h,level,maid,target))else{return false};
 if !h.entity(key.1).is_some_and(|e|e.uuid(h)==Some(f.uuid)&&tagged(h,e)){return false}
 flights().insert(key,f);
 let _=maid.play_sound(h,"minecraft:item.trident.throw",1.,1.);true
}
fn hostile(h:&dyn ServerHost,maid:EntityRef,owner:u128,e:EntityRef)->bool{
 if e==maid||e.level(h)!=maid.level(h){return false}
 let Some(k)=e.kind(h)else{return false};let id=k.id(h);
 if matches!(id.as_str(),super::MAID|"minecraft:player"|"mekanism:robit")||!(k.category(h)==Some(MobCategory::Monster)||h.entity_type_is_enemy(&id)||super::hostile(&id)){return false}
 let Some(l)=h.living(e)else{return false};
 if l.alive(h)!=Some(true)||l.is_tamed(h)==Some(true)||l.owner(h).is_some()||e.entities_team_damage_allowed(h,maid)!=Some(true){return false}
 if let Some(p)=h.player(owner){if e.entities_team_damage_allowed(h,p.entity())!=Some(true){return false}}
 true
}
// Slab intersection on the actual native trident's measured movement, never
// a radius hit or instantaneous shot. Margin is source's age-dependent 0..0.3.
fn contact(from:[f64;3],to:[f64;3],bb:[[f64;3];2],margin:f64)->Option<f64>{
 if !from.iter().chain(to.iter()).chain(bb.iter().flatten()).all(|v|v.is_finite())||!margin.is_finite(){return None}
 let (mut lo,mut hi)=(0.0f64,1.0f64);
 for i in 0..3{
  let min=bb[0][i]-margin;let max=bb[1][i]+margin;
  if min>max{return None}let d=to[i]-from[i];
  if d.abs()<1e-9{if from[i]<min||from[i]>max{return None}}else{
   let a=(min-from[i])/d;let b=(max-from[i])/d;lo=lo.max(a.min(b));hi=hi.min(a.max(b));if lo>hi{return None}
  }
 }
 Some(lo)
}
fn finish(h:&mut dyn ServerHost,key:&Key,e:EntityRef){flights().remove(key);let _=e.discard(h);}
pub(crate) fn tick(h:&mut dyn ServerHost,level:LevelRef){
 let (Some(dim),Some(now))=(level.dimension().id(h),level.game_time(h))else{return};
 let work:Vec<_>=flights().iter().filter(|(k,_)|k.0==dim).map(|(k,f)|(k.clone(),f.clone())).collect();
 for (key,mut f) in work{
  let Some(e)=h.entity(key.1).filter(|e|e.uuid(h)==Some(f.uuid)&&e.level(h)==Some(level)&&tagged(h,*e))else{flights().remove(&key);continue};
  let maid=h.entity(f.maid).filter(|v|v.uuid(h)==Some(f.maid_uuid)&&v.level(h)==Some(level)&&v.kind(h).is_some_and(|k|k.id(h)==super::MAID)&&h.living(*v).and_then(|l|l.alive(h))==Some(true)&&super::owner_id(h,v.id())==Some(f.owner));
  let (Some(maid),Some(pos))=(maid,e.position(h))else{finish(h,&key,e);continue};
  if now>=f.expiry||now<f.start||!level.is_loaded(h,pos.map(|v|v.floor()as i32)){finish(h,&key,e);continue}
  let travelled=distance(f.previous,pos);
  if !travelled.is_finite()||travelled>4.5{finish(h,&key,e);continue}
  if travelled<0.001{if now>f.start+1{finish(h,&key,e);}continue}
  let Some(clip)=level.clip(h,f.previous,pos,ClipBlock::Collider,ClipFluid::None)else{finish(h,&key,e);continue};
  let to=if clip.miss{pos}else{clip.location};
  let margin=((now.saturating_sub(f.start)as f64-2.)/20.).clamp(0.,0.3);
  let lo=std::array::from_fn(|i|f.previous[i].min(to[i])-margin-0.25);
  let hi=std::array::from_fn(|i|f.previous[i].max(to[i])+margin+0.25);
  let mut best:Option<(EntityRef,f64)> =None;
  if let Some(es)=level.entities_in(h,lo,hi){
   for v in es.into_iter().take(64){
    if !hostile(h,maid,f.owner,v){continue}
    let Some(bb)=v.bounding_box(h)else{continue};
    let Some(t)=contact(f.previous,to,bb,margin)else{continue};
    // Expanded hit boxes never let a trident clip through an opaque wall.
    let mid=std::array::from_fn(|i|(bb[0][i]+bb[1][i])*0.5);
    if !level.clip(h,f.previous,mid,ClipBlock::Collider,ClipFluid::None).is_some_and(|c|c.miss){continue}
    if best.is_none_or(|(_,prev)|t<prev){best=Some((v,t));}
   }
  }
  if let Some((v,_))=best{
   // Retire first: one flight can never deal damage twice, even if a
   // damage listener recursively enters this module.
   flights().remove(&key);
   if hostile(h,maid,f.owner,v){
    let name=v.kind(h).map(|k|k.id(h)).unwrap_or_default();
    // As in the original Java task, do not scale trident damage by affection.
    let damage=hit_damage(f.impaling,h.entity_type_in_tag(&name,"minecraft:sensitive_to_impaling"));
    if name=="minecraft:breeze"{let _=v.play_sound(h,"minecraft:entity.breeze.deflect",1.,1.);}
    else if v.hurt(h,"minecraft:trident",damage,Some(e),Some(maid))==Some(true){
     let _=v.play_sound(h,"minecraft:item.trident.hit",1.,1.);
     if f.channeling&&level.is_thundering(h)==Some(true){
      if let Some(at)=v.position(h).filter(|p|level.can_see_sky(h,p.map(|x|x.floor()as i32))==Some(true)){
       // Native visual-only lightning keeps original flash/thunder without
       // unattributed player/friendly damage, ignition or mob conversion.
       if level.strike_lightning(h,at,true)&&hostile(h,maid,f.owner,v){let _=v.hurt(h,"minecraft:lightning_bolt",5.,Some(e),Some(maid));}
      }
     }
    }
   }
   let _=e.discard(h);continue
  }
  if !clip.miss||e.velocity(h).is_some_and(|v|distance([0.;3],v)<0.02){finish(h,&key,e);continue}
  f.previous=pos;flights().insert(key,f);
 }
}
#[cfg(test)]mod tests{
 use super::*;
 #[test]fn original_channeling_danger_and_damage(){
  assert!(danger(true,true,false,5.99));assert!(!danger(true,true,false,6.));assert!(!danger(true,true,true,3.));assert!(!danger(true,false,false,3.));assert!(!danger(false,true,false,3.));
  assert_eq!(hit_damage(5,false),8.);assert_eq!(hit_damage(3,true),15.5);
 }
 #[test]fn real_swept_contact_is_bounded_by_the_native_path(){
  let bb=[[2.,0.,-0.2],[3.,1.,0.2]];
  assert_eq!(contact([0.,0.5,0.],[4.,0.5,0.],bb,0.),Some(0.5));
  assert!(contact([0.,0.5,0.],[1.9,0.5,0.],bb,0.).is_none());
  assert!(contact([0.,2.,0.],[4.,2.,0.],bb,0.).is_none());
  assert!(contact([0.,0.5,0.],[f64::NAN,0.5,0.],bb,0.).is_none());
 }
}
