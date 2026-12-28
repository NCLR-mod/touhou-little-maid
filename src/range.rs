use mod_api::*;
use super::maid_inventory as inv;

pub fn ready(h:&mut dyn ServerHost,e:EntityRef,m:usize)->bool{
 let Some(l)=h.living(e) else{return false};
 let Some(tool)=l.equipment(h,EquipmentSlot::MainHand)else{return false};
 let name=tool.item().id(h);
 match m{
  4=>name=="minecraft:bow" && inv::pack_arrow(h,e.id(),false).is_some(),
  5=>name=="minecraft:crossbow" && (rocket(h,e)||inv::pack_arrow(h,e.id(),false).is_some()),
  6=>matches!(name.as_str(),"touhou_little_maid:hakurei_gohei"|"touhou_little_maid:sanae_gohei"),
  7=>name=="minecraft:trident",
  _=>false
 }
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
  if h.transaction(|h,_|fire_arrow(h,level,e,target,m)).is_err(){return false}
  let pitch=if m==4{let r=(level.game_time(h).unwrap_or(0)as u64).wrapping_mul(6364136223846793005).wrapping_add(u64::from(e.id()));1./(0.8+((r>>32)%1000)as f32/1000.*0.4)}else{1.};
  e.play_sound(h,sound,1.,pitch);return true
 }
 if targets.is_empty(){return false}
 if h.transaction(|h,_|{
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
  if !fireworks {
   if !targets.iter().take(if m==6{3}else{1}).map(|(t,_,_)|physical(h,level,e,*t,m,damage)).fold(false,|a,b|a||b){return Err(())}
  }
  Ok(())
 }).is_err(){return false}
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
fn arrow_ballistics(mode:usize,distance:f64)->(f32,f32){if mode==4{((distance/10.).clamp(1.6,3.2) as f32,(1.-(distance/100.).clamp(0.,0.9))as f32)}else{(1.6,1.)}}
fn arrow_damage(mode:usize,favor_base:f32,power:u32)->f64{
 let base=2.+if mode==4&&power>0{0.5*f64::from(power)+0.5}else{0.};
 if mode==4{base*(f64::from(favor_base)/2.).max(1.)}else{base}
}
// Use the engine's real projectile constructor with one exact ammunition stack.
// Transactional spawn means a rejected launch or property write rolls back ammo
// and wear together; no command-generated arrow or new copies of components.
fn fire_arrow(h:&mut dyn ServerHost,level:LevelRef,e:EntityRef,target:EntityRef,mode:usize)->Result<(),()>{
 let l=h.living(e).ok_or(())?;
 let weapon=l.equipment(h,EquipmentSlot::MainHand).ok_or(())?;
 let expected=if mode==4{"minecraft:bow"}else{"minecraft:crossbow"};if weapon.item().id(h)!=expected{return Err(())}
 let (a,b)=(e.eye_position(h).ok_or(())?,target.eye_position(h).ok_or(())?);
 let d=[b[0]-a[0],b[1]-a[1],b[2]-a[2]];let distance=(d[0]*d[0]+d[1]*d[1]+d[2]*d[2]).sqrt();if !distance.is_finite()||distance<0.01{return Err(())}
 let infinite=mode==4&&enchant(&weapon,"minecraft:infinity")>0;
 let ammo=inv::pack_arrow(h,e.id(),!infinite).ok_or(())?;
 let kind=Identifier::parse(arrow_entity_id(&ammo.item().id(h)).ok_or(())?).map_err(|_|())?;
 let next=weapon.hurt_and_break(h,level,1,None).map_err(|_|())?;
 if l.set_equipment(h,EquipmentSlot::MainHand,next)!=Ok(true){return Err(())}
 // Bow source uses direct eye-to-eye aiming, no gravity, adaptive speed and
 // accuracy, then multiplies arrow base damage by favorability attack / 2.
 let (speed,spread)=arrow_ballistics(mode,distance);
 let horizontal=d[0].hypot(d[2]).max(0.001);
 let aim_y=if mode==4{d[1]}else{d[1]+horizontal*0.055};
 let yaw=(-d[0].atan2(d[2])).to_degrees()as f32;let pitch=(-aim_y.atan2(horizontal)).to_degrees()as f32;
 if !e.set_rotation(h,yaw,pitch){return Err(())}
 let base=arrow_damage(mode,inv::attack_damage(h,e),enchant(&weapon,"minecraft:power"));
 let p=h.spawn_projectile_from_rotation(l,&kind,&ammo,0.,speed,spread).ok_or(())?;
 if !p.set_base_damage(h,base)||!p.set_pickup(h,if infinite{ArrowPickup::Disallowed}else{ArrowPickup::Allowed}){return Err(())}
 if mode==4&&!p.entity().set_no_gravity(h,true){return Err(())}
 if mode==5{let pierce=enchant(&weapon,"minecraft:piercing").min(i8::MAX as u32)as i8;if p.set_pierce_level(h,pierce).is_err(){return Err(())}}
 // Entity fire setter is the native arrow's burning state; flame is not a
 // synthetic damage event. Existing owner/target filtering remains active.
 if mode==4&&enchant(&weapon,"minecraft:flame")>0{let _=p.entity().set_remaining_fire_ticks(h,100);}
 Ok(())
}

const MAID_BULLET:&str="touhou_little_maid:maid_danmaku";
fn physical(h:&mut dyn ServerHost,l:LevelRef,e:EntityRef,t:EntityRef,m:usize,damage:f32)->bool{
 let (Some(a),Some(b),Some(living))=(e.eye_position(h),t.eye_position(h),h.living(e))else{return false};
 let dx=b[0]-a[0];let dz=b[2]-a[2];let dy=b[1]-a[1];let dist=dx.hypot(dz).max(0.1);
 if m==6{
  let (Ok(kind),Some(ammo))=(Identifier::parse(MAID_BULLET),super::maid_items::new_stack(h,"maid_danmaku"))else{return false};
  let _=e.set_rotation(h,(-dx.atan2(dz)).to_degrees() as f32,(-dy.atan2(dist)).to_degrees()as f32);
  return h.spawn_projectile_from_rotation(living,&kind,&ammo,0.,1.0,0.0).is_some()
 }
 if m!=7{return false}
 let Some(owner)=e.uuid(h)else{return false};
 let vy=dy+dist*0.055;let len=(dx*dx+vy*vy+dz*dz).sqrt().max(0.1);let speed=if m==7{1.8}else{1.6};
 let vel=[dx*speed/len,vy*speed/len,dz*speed/len];
 let mut nbt=Compound::new();nbt.insert("Motion".into(),Tag::List(vel.into_iter().map(|v|Tag::Double(v.to_bits())).collect()));
 nbt.insert("pickup".into(),Tag::Byte(0));nbt.insert("damage".into(),Tag::Double((f64::from(damage)/speed).to_bits()));
 nbt.insert("Owner".into(),Tag::IntArray(vec![(owner>>96)as i32,(owner>>64)as i32,(owner>>32)as i32,owner as i32]));
 if m==7{if let Some(n)=living.equipment(h,EquipmentSlot::MainHand).and_then(|s|s.to_nbt(h)){nbt.insert("item".into(),Tag::Compound(n));}}
 let Some(dim)=l.dimension().id(h)else{return false};
 let Some(id)=h.summon(&dim,"minecraft:trident",[a[0],a[1]-0.10,a[2]],nbt)else{return false};
 let Some(p)=h.entity(id)else{return true};
 if h.projectile(p).is_some_and(|p|p.set_owner(h,Some(e))&&p.set_pickup(h,ArrowPickup::Disallowed))&&p.set_velocity(h,vel){true}else{!p.discard(h)}
}
pub fn impact(h:&mut dyn ServerHost,event:&ProjectileImpactEvent<'_>)->Flow{
 if !matches!(event.kind,"minecraft:arrow"|"minecraft:spectral_arrow"|"minecraft:trident"|MAID_BULLET){return Flow::Continue}
 let (Some(o),Some(t))=(h.entity(event.owner),event.entity.and_then(|id|h.entity(id)))else{return Flow::Continue};
 if o.kind(h).is_some_and(|k|k.id(h)==super::MAID){
  let enemy=t.kind(h).is_some_and(|k|{let id=k.id(h);id!=super::MAID&&id!="minecraft:player"&&(k.category(h)==Some(MobCategory::Monster)||h.entity_type_is_enemy(&id)||super::hostile(&id))});
  if !enemy{return Flow::Cancel}
 }
 Flow::Continue
}

#[cfg(test)]mod tests{
 use super::*;
 #[test]fn arrow_variants_keep_native_entity_type(){assert_eq!(arrow_entity_id("minecraft:tipped_arrow"),Some("minecraft:arrow"));assert_eq!(arrow_entity_id("minecraft:spectral_arrow"),Some("minecraft:spectral_arrow"));assert!(is_arrow("minecraft:arrow"));assert!(!is_arrow("minecraft:firework_rocket"));}
 #[test]fn source_bow_distance_and_favorability(){assert_eq!(arrow_ballistics(4,10.).0,1.6);assert_eq!(arrow_ballistics(4,20.).0,2.);assert_eq!(arrow_ballistics(4,90.).0,3.2);assert!((arrow_ballistics(4,100.).1-0.1).abs()<0.001);assert_eq!(arrow_damage(4,2.,0),2.);assert_eq!(arrow_damage(4,6.,0),6.);assert_eq!(arrow_damage(4,4.,2),7.);assert_eq!(arrow_ballistics(5,48.).0,1.6);}
}
