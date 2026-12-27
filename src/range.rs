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
  let _=target.hurt(h,kind,damage,Some(e),Some(e));
 }
}
