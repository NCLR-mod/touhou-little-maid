use mod_api::*;
use super::maid_inventory as inv;

pub fn ready(h:&mut dyn ServerHost,e:EntityRef,m:usize)->bool{
 let Some(l)=h.living(e) else{return false};
 let Some(tool)=l.equipment(h,EquipmentSlot::MainHand)else{return false};
 let name=tool.item().id(h);
 match m{
  4=>name=="minecraft:bow" && inv::pack_has(h,e.id(),"minecraft:arrow"),
  5=>name=="minecraft:crossbow" && (rocket(h,e)||inv::pack_has(h,e.id(),"minecraft:arrow")),
  6=>matches!(name.as_str(),"touhou_little_maid:hakurei_gohei"|"touhou_little_maid:sanae_gohei"),
  7=>name=="minecraft:trident",
  _=>false
 }
}
fn rocket(h:&dyn ServerHost,e:EntityRef)->bool{
 h.living(e).and_then(|l|l.equipment(h,EquipmentSlot::OffHand)).is_some_and(|s|s.item().id(h)=="minecraft:firework_rocket")
}
pub fn fire(h:&mut dyn ServerHost,level:LevelRef,e:EntityRef,m:usize,from:[f64;3],targets:&[(EntityRef,[f64;3],f64)],fx:Option<ParticleKey>){
 let Some(l)=h.living(e)else{return};
 let fireworks=m==5 && rocket(h,e);
 let (period,damage,sound,kind)=match m{
 4=>(20,5.,"minecraft:entity.arrow.shoot","minecraft:arrow"),
 5 if fireworks=>(40,9.,"minecraft:item.crossbow.shoot","minecraft:fireworks"),
 5=>(40,8.,"minecraft:item.crossbow.shoot","minecraft:arrow"),
 6=>(20,4.,"minecraft:entity.evoker.cast_spell","minecraft:indirect_magic"),
 7=>(30,8.,"minecraft:item.trident.throw","minecraft:trident"),
 _=>return
 };
 if level.game_time(h).is_none_or(|t|t%period!=0){return}
 if h.transaction(|h,_|{
  if fireworks{
   let mut s=l.equipment(h,EquipmentSlot::OffHand).ok_or(())?;
   let next=if s.count()>1{s.set_count(s.count()-1).map_err(|_|())?;Some(s)}else{None};
   if l.set_equipment(h,EquipmentSlot::OffHand,next)!=Ok(true){return Err(())}
  }else if m==4||m==5 {inv::pack_take_one(h,e.id(),"minecraft:arrow").ok_or(())?;}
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
 }).is_err(){return}
 super::rig::attack(h,e);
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
 let Some(owner)=e.uuid(h)else{return false};
 let vy=dy+dist*0.055;let len=(dx*dx+vy*vy+dz*dz).sqrt().max(0.1);let speed=if m==7{1.8}else{1.6};
 let vel=[dx*speed/len,vy*speed/len,dz*speed/len];
 let mut nbt=Compound::new();nbt.insert("Motion".into(),Tag::List(vel.into_iter().map(|v|Tag::Double(v.to_bits())).collect()));
 nbt.insert("pickup".into(),Tag::Byte(0));nbt.insert("damage".into(),Tag::Double((f64::from(damage)/speed).to_bits()));
 nbt.insert("Owner".into(),Tag::IntArray(vec![(owner>>96)as i32,(owner>>64)as i32,(owner>>32)as i32,owner as i32]));
 if m==7{if let Some(n)=living.equipment(h,EquipmentSlot::MainHand).and_then(|s|s.to_nbt(h)){nbt.insert("item".into(),Tag::Compound(n));}}
 let Some(dim)=l.dimension().id(h)else{return false};
 let Some(id)=h.summon(&dim,if m==7{"minecraft:trident"}else{"minecraft:arrow"},[a[0],a[1]-0.10,a[2]],nbt)else{return false};
 let Some(p)=h.entity(id)else{return true};
 if h.projectile(p).is_some_and(|p|p.set_owner(h,Some(e))&&p.set_pickup(h,ArrowPickup::Disallowed))&&p.set_velocity(h,vel){true}else{!p.discard(h)}
}
pub fn impact(h:&mut dyn ServerHost,event:&ProjectileImpactEvent<'_>)->Flow{
 if !matches!(event.kind,"minecraft:arrow"|"minecraft:trident"|MAID_BULLET){return Flow::Continue}
 let (Some(o),Some(t))=(h.entity(event.owner),event.entity.and_then(|id|h.entity(id)))else{return Flow::Continue};
 if o.kind(h).is_some_and(|k|k.id(h)==super::MAID){
  let enemy=t.kind(h).is_some_and(|k|{let id=k.id(h);id!=super::MAID&&id!="minecraft:player"&&(h.entity_type_is_enemy(&id)||super::hostile(&id))});
  if !enemy{return Flow::Cancel}
 }
 Flow::Continue
}
