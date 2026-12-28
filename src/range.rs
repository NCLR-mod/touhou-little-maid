use mod_api::*;
use super::maid_inventory as inv;
use std::collections::HashSet;
use std::sync::{LazyLock,Mutex};

// NCLR requests projectile-impact listeners explicitly, otherwise the hook is
// never dispatched. Track our own in-flight/saved projectiles, with a firm cap;
// never enable the more costly impact snapshot path for an idle world.
const SHOT_TAG:&str="tlm_maid_projectile_v1";
const MAX_TRACKED:usize=1024;
static SHOTS:LazyLock<Mutex<HashSet<(String,u32)>>>=LazyLock::new(||Mutex::new(HashSet::new()));
fn shots()->std::sync::MutexGuard<'static,HashSet<(String,u32)>>{SHOTS.lock().unwrap_or_else(|e|e.into_inner())}
fn shot_kind(kind:&str)->bool{matches!(kind,"minecraft:arrow"|"minecraft:spectral_arrow"|"minecraft:trident"|MAID_BULLET)}
pub(crate) fn hears()->bool{!shots().is_empty()}
pub(crate) fn reset(){shots().clear();}
fn can_fire(count:usize)->bool{shots().len().saturating_add(count)<=MAX_TRACKED}
fn tag_shot(h:&mut dyn ServerHost,e:EntityRef)->bool{e.add_tag(h,SHOT_TAG)||e.tags(h).is_some_and(|tags|tags.iter().any(|t|t==SHOT_TAG))}
fn register_shot(all:&mut HashSet<(String,u32)>,dim:&str,id:u32)->bool{
 let key=(dim.to_owned(),id);
 if all.contains(&key){return true}
 if all.len()>=MAX_TRACKED{return false}
 all.insert(key);true
}
fn remember(h:&dyn ServerHost,dim:&str,ids:&[u32])->usize{
 let live:Vec<_>=ids.iter().copied().filter(|id|h.entity(*id).is_some()).collect();
 let mut all=shots();live.into_iter().filter(|id|register_shot(&mut all,dim,*id)).count()
}
pub(crate) fn join(h:&dyn ServerHost,e:&EntityJoinLevelEvent<'_>)->bool{
 if !e.loaded_from_disk||!shot_kind(e.kind){return false}
 if !h.entity(e.entity).is_some_and(|v|v.tags(h).is_some_and(|t|t.iter().any(|s|s==SHOT_TAG))){return false}
 !register_shot(&mut shots(),e.dimension,e.entity)
}
pub(crate) fn leave(e:&EntityLeaveLevelEvent<'_>){
 if shot_kind(e.kind){shots().remove(&(e.dimension.to_owned(),e.entity));}
}
pub(crate) fn prune(h:&dyn ServerHost,level:LevelRef){
 let Some(now)=level.game_time(h)else{return};if now%20!=0||!hears(){return}
 let Some(dim)=level.dimension().id(h)else{return};
 let mut ids:Vec<_>=shots().iter().filter(|(d,_)|d==&dim).map(|(_,id)|*id).collect();if ids.is_empty(){return}
 ids.sort_unstable();let start=(now.div_euclid(20)as usize).wrapping_mul(16)%ids.len();ids.rotate_left(start);
 let missing:Vec<_>=ids.into_iter().take(16).filter(|id|h.entity(*id).is_none_or(|e|e.level(h)!=Some(level))).collect();
 let mut all=shots();for id in missing{all.remove(&(dim.clone(),id));}
}


pub fn ready(h:&mut dyn ServerHost,e:EntityRef,m:usize)->bool{
 let Some(l)=h.living(e) else{return false};
 let Some(tool)=l.equipment(h,EquipmentSlot::MainHand)else{return false};
 let name=tool.item().id(h);
 match m{
  4=>name=="minecraft:bow" && arrow_ammo(h,e,false).is_some(),
  5=>name=="minecraft:crossbow" && (rocket(h,e)||arrow_ammo(h,e,false).is_some()),
  6=>matches!(name.as_str(),"touhou_little_maid:hakurei_gohei"|"touhou_little_maid:sanae_gohei"),
  7=>name=="minecraft:trident",
  _=>false
 }
}
// Original getAvailableInv(true) checks hands before the backpack. The
// main hand is the bow/crossbow, so an actual offhand arrow takes priority.
fn arrow_ammo(h:&mut dyn ServerHost,e:EntityRef,consume:bool)->Option<ItemStack>{
 let l=h.living(e)?;
 if let Some(s)=l.equipment(h,EquipmentSlot::OffHand).filter(|s|is_arrow(&s.item().id(h))){
  let mut one=s.clone();one.set_count(1).ok()?;
  if consume&&l.set_equipment(h,EquipmentSlot::OffHand,s.shrink(1))!=Ok(true){return None}
  return Some(one)
 }
 inv::pack_arrow(h,e.id(),consume)
}
fn rocket(h:&dyn ServerHost,e:EntityRef)->bool{
 h.living(e).and_then(|l|l.equipment(h,EquipmentSlot::OffHand)).is_some_and(|s|s.item().id(h)=="minecraft:firework_rocket")
}
pub fn fire(h:&mut dyn ServerHost,level:LevelRef,e:EntityRef,m:usize,from:[f64;3],targets:&[(EntityRef,[f64;3],f64)],fx:Option<ParticleKey>){
 // Danmaku/trident retain their existing work-scheduler cadence. Bow and
 // crossbow no longer use a globally synchronized modulo shot.
 let period=if m==6{20}else if m==7{30}else{return};
 if level.game_time(h).is_some_and(|t|t%period==0){let _=fire_now(h,level,e,m,from,targets,fx);}
}
pub(crate) fn fire_now(h:&mut dyn ServerHost,level:LevelRef,e:EntityRef,m:usize,from:[f64;3],targets:&[(EntityRef,[f64;3],f64)],fx:Option<ParticleKey>)->bool{
 let Some(l)=h.living(e)else{return false};
 let fireworks=m==5 && rocket(h,e);
 let (damage,sound,kind)=match m{
 4=>(5.,"minecraft:entity.skeleton.shoot","minecraft:arrow"),
 5 if fireworks=>(9.,"minecraft:item.crossbow.shoot","minecraft:fireworks"),
 5=>(8.,"minecraft:item.crossbow.shoot","minecraft:arrow"),
 6=>(4.,"minecraft:entity.evoker.cast_spell","minecraft:indirect_magic"),
 7=>(8.,"minecraft:item.trident.throw","minecraft:trident"),
 _=>return false
 };
 if (m==4||m==5)&&!fireworks{
  let Some(&(target,_,_))=targets.first()else{return false};
  let Some(dim)=level.dimension().id(h)else{return false};
  let Ok(ids)=h.transaction(|h,_|fire_arrow(h,level,e,target,m))else{return false};
  let count=remember(h,&dim,&ids);
  // Source plays a separate variable-pitch sound for each fired projectile.
  for i in 0..count{
   let r=(level.game_time(h).unwrap_or(0)as u64).wrapping_mul(6364136223846793005).wrapping_add(u64::from(e.id())).wrapping_add((i as u64).wrapping_mul(1442695040888963407));
   let pitch=1./(0.8+((r>>32)%1000)as f32/1000.*0.4);
   e.play_sound(h,sound,1.,pitch);
  }
  return count!=0
 }
 if targets.is_empty(){return false}
 let Some(dim)=level.dimension().id(h)else{return false};
 if !fireworks&&!can_fire(if m==6{targets.len().min(3)}else{1}){return false}
 let Ok(ids)=h.transaction(|h,_|{
  if fireworks{
   let mut s=l.equipment(h,EquipmentSlot::OffHand).ok_or(())?;
   let next=if s.count()>1{s.set_count(s.count()-1).map_err(|_|())?;Some(s)}else{None};
   if l.set_equipment(h,EquipmentSlot::OffHand,next)!=Ok(true){return Err(())}
  }
  let mut s=l.equipment(h,EquipmentSlot::MainHand).ok_or(())?;
  let res=ItemResource::of(&s);
  if res.value(h,&ComponentId::new("minecraft:unbreakable").unwrap()).is_none(){
   if let Some(Tag::Int(max))=res.value(h,&ComponentId::new("minecraft:max_damage").unwrap()){
    let n=s.damage().saturating_add(1);
    let next=if n>=max as u32{None}else{s.set_damage(n);Some(s)};
    if l.set_equipment(h,EquipmentSlot::MainHand,next)!=Ok(true){return Err(())}
   }
  }
  let mut ids=Vec::new();
  if !fireworks {
   for (t,_,_) in targets.iter().take(if m==6{3}else{1}){if let Some(id)=physical(h,level,e,*t,m,damage){ids.push(id);}}
   if ids.is_empty(){return Err(())}
  }
  Ok(ids)
 })else{return false};
 if !fireworks&&remember(h,&dim,&ids)==0{return false}
 if m!=5{super::rig::attack(h,e);}
 e.play_sound(h,sound,0.65,1.);
 for &(target,to,_) in targets.iter().take(if m==6{3}else{1}){
  if let Some(key)=fx{
   for i in 1..=8{
    let f=i as f64/8.;
    level.send_particles(h,&ParticleOptions::simple(key),None,[from[0]+(to[0]-from[0])*f,from[1]+1.3+(to[1]-from[1]-0.5)*f,from[2]+(to[2]-from[2])*f],[0.03;3],0.,1);
   }
  }
  if fireworks{let _=target.hurt(h,kind,damage,Some(e),Some(e));}
 }
 true
}

pub(crate) fn is_arrow(id:&str)->bool{matches!(id,"minecraft:arrow"|"minecraft:spectral_arrow"|"minecraft:tipped_arrow")}
fn arrow_entity_id(ammo:&str)->Option<&'static str>{match ammo{"minecraft:spectral_arrow"=>Some("minecraft:spectral_arrow"),"minecraft:arrow"|"minecraft:tipped_arrow"=>Some("minecraft:arrow"),_=>None}}
fn enchant(stack:&ItemStack,id:&str)->u32{stack.enchantments().into_iter().find(|(name,_)|name.as_str()==id).map_or(0,|(_,level)|level as u32)}
fn arrow_ballistics(_mode:usize,distance:f64)->(f32,f32){
 // EntityMaid.shootCrossbowProjectile overrides vanilla targeting with the
 // same direct long-range adaptive velocity/accuracy as the bow.
 ((distance/10.).clamp(1.6,3.2)as f32,(1.-(distance/100.).clamp(0.,0.9))as f32)
}
fn arrow_damage(mode:usize,favor_base:f32,power:u32)->f64{
 let base=2.+if mode==4&&power>0{0.5*f64::from(power)+0.5}else{0.};
 // Original EntityMaid also scales AbstractArrow from a crossbow.
 base*(f64::from(favor_base)/2.).max(1.)
}
fn shot_count(mode:usize,multishot:u32)->usize{if mode==5&&multishot>0{3}else{1}}
fn arrow_pickup(infinite:bool,index:usize)->ArrowPickup{
 if infinite{ArrowPickup::Disallowed}else if index>0{ArrowPickup::CreativeOnly}else{ArrowPickup::Allowed}
}
// Use the engine's real projectile constructor with one exact ammunition stack.
// Transactional spawn means a rejected launch or property write rolls back ammo
// and wear together; no command-generated arrow or new copies of components.
fn fire_arrow(h:&mut dyn ServerHost,level:LevelRef,e:EntityRef,target:EntityRef,mode:usize)->Result<Vec<u32>,()>{
 let l=h.living(e).ok_or(())?;
 let weapon=l.equipment(h,EquipmentSlot::MainHand).ok_or(())?;
 let expected=if mode==4{"minecraft:bow"}else{"minecraft:crossbow"};if weapon.item().id(h)!=expected{return Err(())}
 let (a,b)=(e.eye_position(h).ok_or(())?,target.eye_position(h).ok_or(())?);
 let d=[b[0]-a[0],b[1]-a[1],b[2]-a[2]];let aim_distance=(d[0]*d[0]+d[1]*d[1]+d[2]*d[2]).sqrt();
 if !aim_distance.is_finite()||aim_distance<0.01{return Err(())}
 let distance=e.position(h).zip(target.position(h)).map(|(p,t)|(0..3).map(|i|(p[i]-t[i]).powi(2)).sum::<f64>().sqrt()).filter(|v|v.is_finite()).unwrap_or(aim_distance);
 let infinite=mode==4&&enchant(&weapon,"minecraft:infinity")>0;
 let count=shot_count(mode,enchant(&weapon,"minecraft:multishot"));
 if !can_fire(count){return Err(())}
 // Crossbow Multishot loads one actual ammo stack and gives the two extra
 // arrows creative-only pickup. Keep its real data, never consume three.
 let ammo=arrow_ammo(h,e,!infinite).ok_or(())?;
 let kind=Identifier::parse(arrow_entity_id(&ammo.item().id(h)).ok_or(())?).map_err(|_|())?;
 // Original EntityMaid deliberately ignores the projectileAngle argument
 // (unlike a vanilla player crossbow): every arrow is aimed at the actual
 // target, with its own native random spread, and flies without gravity.
 let(speed,spread)=arrow_ballistics(mode,distance);
 let horizontal=d[0].hypot(d[2]).max(0.001);
 let yaw=(-d[0].atan2(d[2])).to_degrees()as f32;let pitch=(-d[1].atan2(horizontal)).to_degrees()as f32;
 if !e.set_rotation(h,yaw,pitch){return Err(())}
 let base=arrow_damage(mode,inv::attack_damage(h,e),enchant(&weapon,"minecraft:power"));
 let pierce=if mode==5{enchant(&weapon,"minecraft:piercing").min(i8::MAX as u32)as i8}else{0};
 let flame=mode==4&&enchant(&weapon,"minecraft:flame")>0;
 let mut current=Some(weapon);let mut ids=Vec::with_capacity(count);
 for index in 0..count{
  let Some(w)=current.take()else{break};
  let p=h.spawn_projectile_from_rotation(l,&kind,&ammo,0.,speed,spread).ok_or(())?;
  let entity=p.entity();
  if !p.set_base_damage(h,base)||!p.set_pickup(h,arrow_pickup(infinite,index))||!entity.set_no_gravity(h,true)||!tag_shot(h,entity){return Err(())}
  if mode==5&&p.set_pierce_level(h,pierce).is_err(){return Err(())}
  if flame{let _=entity.set_remaining_fire_ticks(h,100);}
  ids.push(entity.id());
  // Original ProjectileWeaponItem.shoot charges one native durability per
  // arrow and stops the volley as soon as the crossbow breaks. Unbreaking,
  // damage events and breaking are delegated to the host per emitted shot.
  let next=w.hurt_and_break(h,level,1,None).map_err(|_|())?;
  if l.set_equipment(h,EquipmentSlot::MainHand,next.clone())!=Ok(true){return Err(())}
  current=next;
 }
 if ids.is_empty(){return Err(())}
 Ok(ids)
}

const MAID_BULLET:&str="touhou_little_maid:maid_danmaku";
fn physical(h:&mut dyn ServerHost,l:LevelRef,e:EntityRef,t:EntityRef,m:usize,damage:f32)->Option<u32>{
 let (Some(a),Some(b),Some(living))=(e.eye_position(h),t.eye_position(h),h.living(e))else{return None};
 let dx=b[0]-a[0];let dz=b[2]-a[2];let dy=b[1]-a[1];let dist=dx.hypot(dz).max(0.1);
 if m==6{
  let (Ok(kind),Some(ammo))=(Identifier::parse(MAID_BULLET),super::maid_items::new_stack(h,"maid_danmaku"))else{return None};
  let _=e.set_rotation(h,(-dx.atan2(dz)).to_degrees() as f32,(-dy.atan2(dist)).to_degrees()as f32);
  let projectile=h.spawn_projectile_from_rotation(living,&kind,&ammo,0.,1.0,0.0)?.entity();
  if tag_shot(h,projectile){return Some(projectile.id())}
  let _=projectile.discard(h);return None
 }
 if m!=7{return None}
 let Some(owner)=e.uuid(h)else{return None};
 let vy=dy+dist*0.055;let len=(dx*dx+vy*vy+dz*dz).sqrt().max(0.1);let speed=if m==7{1.8}else{1.6};
 let vel=[dx*speed/len,vy*speed/len,dz*speed/len];
 let mut nbt=Compound::new();nbt.insert("Motion".into(),Tag::List(vel.into_iter().map(|v|Tag::Double(v.to_bits())).collect()));
 nbt.insert("pickup".into(),Tag::Byte(0));nbt.insert("damage".into(),Tag::Double((f64::from(damage)/speed).to_bits()));
 nbt.insert("Owner".into(),Tag::IntArray(vec![(owner>>96)as i32,(owner>>64)as i32,(owner>>32)as i32,owner as i32]));
 if m==7{if let Some(n)=living.equipment(h,EquipmentSlot::MainHand).and_then(|s|s.to_nbt(h)){nbt.insert("item".into(),Tag::Compound(n));}}
 nbt.insert("Tags".into(),Tag::List(vec![Tag::String(SHOT_TAG.into())]));
 let dim=l.dimension().id(h)?;
 let id=h.summon(&dim,"minecraft:trident",[a[0],a[1]-0.10,a[2]],nbt)?;
 let p=h.entity(id)?;
 if h.projectile(p).is_some_and(|p|p.set_owner(h,Some(e))&&p.set_pickup(h,ArrowPickup::Disallowed))&&p.set_velocity(h,vel)&&tag_shot(h,p){Some(id)}else{let _=p.discard(h);None}
}
pub fn impact(h:&mut dyn ServerHost,event:&ProjectileImpactEvent<'_>)->Flow{
 if !shot_kind(event.kind)||event.entity.is_none(){return Flow::Continue}
 let ours=shots().contains(&(event.dimension.to_owned(),event.projectile))||
    h.entity(event.owner).is_some_and(|o|o.kind(h).is_some_and(|k|k.id(h)==super::MAID));
 if !ours{return Flow::Continue}
 // Tracked shots remain ours even after their maid dies or unloads. Never
 // infer a missing entity is hostile. Block impacts and ordinary player
 // projectiles remain entirely native.
 let enemy=event.entity.and_then(|id|h.entity(id)).is_some_and(|t|{
   t.kind(h).is_some_and(|k|{let id=k.id(h);id!=super::MAID&&id!="minecraft:player"&&id!="mekanism:robit"&&
   (k.category(h)==Some(MobCategory::Monster)||h.entity_type_is_enemy(&id)||super::hostile(&id))})
 });
 if enemy{Flow::Continue}else{Flow::Cancel}
}

#[cfg(test)]mod tests{
 use super::*;
 #[test]fn arrow_variants_keep_native_entity_type(){assert_eq!(arrow_entity_id("minecraft:tipped_arrow"),Some("minecraft:arrow"));assert_eq!(arrow_entity_id("minecraft:spectral_arrow"),Some("minecraft:spectral_arrow"));assert!(is_arrow("minecraft:arrow"));assert!(!is_arrow("minecraft:firework_rocket"));}
 #[test]fn multishot_consumes_one_ammo_and_only_center_is_recoverable(){
  assert_eq!(shot_count(5,0),1);assert_eq!(shot_count(5,1),3);assert_eq!(shot_count(4,1),1);
  assert_eq!(arrow_pickup(false,0),ArrowPickup::Allowed);
  assert_eq!(arrow_pickup(false,1),ArrowPickup::CreativeOnly);
  assert_eq!(arrow_pickup(false,2),ArrowPickup::CreativeOnly);
  assert_eq!(arrow_pickup(true,0),ArrowPickup::Disallowed);
 }
 #[test]fn shot_tracking_is_bounded_idempotent_and_dimension_scoped(){
  let mut all=HashSet::new();
  for i in 1..=MAX_TRACKED{assert!(register_shot(&mut all,"overworld",i as u32));}
  assert!(!register_shot(&mut all,"nether",1));
  assert!(register_shot(&mut all,"overworld",1));
  assert_eq!(all.len(),MAX_TRACKED);
  all.remove(&("overworld".into(),2));
  assert!(register_shot(&mut all,"nether",1));
  assert!(all.contains(&("overworld".into(),1))&&all.contains(&("nether".into(),1)));
 }
 #[test]fn source_crossbow_uses_adaptive_accuracy(){
  for distance in [1.,10.,28.,64.,100.]{assert_eq!(arrow_ballistics(5,distance),arrow_ballistics(4,distance));}
 }
 #[test]fn source_bow_distance_and_favorability(){assert_eq!(arrow_ballistics(4,10.).0,1.6);assert_eq!(arrow_ballistics(4,20.).0,2.);assert_eq!(arrow_ballistics(4,90.).0,3.2);assert!((arrow_ballistics(4,100.).1-0.1).abs()<0.001);assert_eq!(arrow_damage(4,2.,0),2.);assert_eq!(arrow_damage(4,6.,0),6.);assert_eq!(arrow_damage(4,4.,2),7.);assert_eq!(arrow_ballistics(5,48.).0,3.2);assert_eq!(arrow_damage(5,6.,0),6.);assert_eq!(arrow_damage(5,4.,2),4.);}
}
