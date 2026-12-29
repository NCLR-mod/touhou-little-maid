//! Original MaidMeleeAttack timing, using live native equipment and the normal hurt path.
//! The slow navigation scan refreshes existing engagements; only those engagements tick every tick.
use mod_api::*;
use std::{collections::{HashMap,HashSet},sync::{Mutex,OnceLock}};
use super::{maid_inventory as inv,rig,sweeping_ratio,combat_visible};

#[derive(Clone,Copy)]
struct Engagement{maid:EntityRef,maid_uuid:u128,target:EntityRef,target_uuid:u128,owner:u128,work:usize,refreshed:i64,sweep:Option<ParticleKey>}
#[derive(Clone)]
struct Brain{uuid:u128,dim:String,last:i64,next:i64,active:Option<Engagement>}
static BRAINS:OnceLock<Mutex<HashMap<u32,Brain>>>=OnceLock::new();
fn brains()->std::sync::MutexGuard<'static,HashMap<u32,Brain>>{
 BRAINS.get_or_init(||Mutex::new(HashMap::new())).lock().unwrap_or_else(|e|e.into_inner())
}
pub fn reset(){brains().clear();}
pub fn forget(id:u32){brains().remove(&id);}
pub fn cancel(id:u32){if let Some(b)=brains().get_mut(&id){b.active=None;}}
pub fn has_active()->bool{brains().values().any(|b|b.active.is_some())}
fn brain_identity(h:&mut dyn ServerHost,level:LevelRef,maid:EntityRef)->Option<(u128,String,i64)>{
 if maid.level(h)!=Some(level){return None;}
 Some((maid.uuid(h)?,level.dimension().id(h)?,level.game_time(h)?))
}
fn touch<'a>(map:&'a mut HashMap<u32,Brain>,id:u32,uuid:u128,dim:String,now:i64)->&'a mut Brain{
 let brain=map.entry(id).or_insert_with(||Brain{uuid,dim:dim.clone(),last:now,next:now,active:None});
 if brain.uuid!=uuid||brain.dim!=dim||now<brain.last{
  *brain=Brain{uuid,dim,last:now,next:now,active:None};
 }else{brain.last=now;}
 brain
}
pub fn engage(h:&mut dyn ServerHost,level:LevelRef,maid:EntityRef,target:EntityRef,owner:u128,work:usize,sweep:Option<ParticleKey>){
 let Some((uuid,dim,now))=brain_identity(h,level,maid)else{return};
 let Some(target_uuid)=target.uuid(h)else{return};
 let mut m=brains();
 let b=touch(&mut m,maid.id(),uuid,dim,now);
 b.active=Some(Engagement{maid,maid_uuid:uuid,target,target_uuid,owner,work,refreshed:now,sweep});
}
fn cooldown_ticks(speed:f64)->i64{
 if !speed.is_finite()||speed<=0.0{return 20}
 (20.0/speed).floor().clamp(1.,1200.)as i64
}
fn number(t:Option<&Tag>)->Option<f64>{match t{
 Some(Tag::Float(v))=>Some(f64::from(f32::from_bits(*v))),
 Some(Tag::Double(v))=>Some(f64::from_bits(*v)),
 Some(Tag::Int(v))=>Some(f64::from(*v)),
 Some(Tag::Short(v))=>Some(f64::from(*v)),
 Some(Tag::Byte(v))=>Some(f64::from(*v)),_=>None}}
fn modifier_speed(h:&dyn Host,stack:&ItemStack,base:f64)->Option<f64>{
 let key=ComponentId::new("minecraft:attribute_modifiers")?;
 let value=ItemResource::of(stack).value(h,&key)?;
 let rows=match &value{Tag::Compound(c)=>match c.get(&"modifiers".into()){Some(Tag::List(v))=>v,_=>return None},Tag::List(v)=>v,_=>return None};
 let(mut add,mut mb,mut mt,mut seen)=(0.,0.,1.,false);
 for row in rows{
  let Tag::Compound(c)=row else{continue};
  let Some(Tag::String(kind))=c.get(&"type".into())else{continue};
  if !matches!(kind.to_string_lossy().as_str(),"minecraft:attack_speed"|"minecraft:generic.attack_speed"){continue}
  if let Some(Tag::String(slot))=c.get(&"slot".into()){if !matches!(slot.to_string_lossy().as_str(),"mainhand"|"hand"|"any"){continue}}
  let Some(n)=number(c.get(&"amount".into())).filter(|v|v.is_finite())else{continue};
  let op=match c.get(&"operation".into()){Some(Tag::String(t))=>t.to_string_lossy(),_=>"add_value".into()};
  match op.as_str(){"add_value"=>add+=n,"add_multiplied_base"=>mb+=n,"add_multiplied_total"=>mt*=1.+n,_=>continue}
  seen=true;
 }
 seen.then_some((base+add)*(1.+mb)*mt)
}
fn fallback_offset(id:&str)->f64{
 if id.ends_with("_sword"){-2.4}
 else if id.ends_with("_pickaxe"){-2.8}
 else if id.ends_with("_shovel"){-3.0}
 else{match id{
 "minecraft:wooden_axe"|"minecraft:stone_axe"=>-3.2,"minecraft:iron_axe"=>-3.1,
 "minecraft:golden_axe"|"minecraft:diamond_axe"|"minecraft:netherite_axe"=>-3.,
 "minecraft:wooden_hoe"|"minecraft:golden_hoe"=>-3.,"minecraft:stone_hoe"=>-2.,"minecraft:iron_hoe"=>-1.,
 "minecraft:trident"=>-2.9,"minecraft:mace"=>-3.4,_=>0.}}
}
fn attack_speed(h:&dyn Host,maid:EntityRef,weapon:Option<&ItemStack>)->f64{
 let Some(l)=h.living(maid)else{return 1.};
 let name="minecraft:attack_speed";
 // The villager-backed port may not expose this attribute. Use the source
 // maid's vanilla default and actual main-hand component in that case.
 let base=l.attribute_base(h,name).filter(|v|v.is_finite()).unwrap_or(4.);
 if let Some(total)=l.attribute_value(h,name).filter(|v|v.is_finite()){
  if (total-base).abs()>1e-6||weapon.is_none(){return total;}
 }
 weapon.map(|s|modifier_speed(h,s,base).unwrap_or_else(||base+fallback_offset(&s.item().id(h)))).unwrap_or(base)
}
fn durability_cost(id:&str)->i32{
 if ["_axe","_pickaxe","_shovel","_hoe"].iter().any(|suffix|id.ends_with(suffix)){2}else{1}
}
fn reserve(h:&mut dyn ServerHost,level:LevelRef,maid:EntityRef,speed:f64)->bool{
 let Some((uuid,dim,now))=brain_identity(h,level,maid)else{return false};
 let mut m=brains();let b=touch(&mut m,maid.id(),uuid,dim,now);
 if now<b.next{return false}
 b.next=now.saturating_add(cooldown_ticks(speed));true
}
/// Native hurt succeeds before durability, sweep or hit effects. An attempted
/// swing (including shield/immune target) still enters the original cooldown.
pub fn strike(h:&mut dyn ServerHost,level:LevelRef,maid:EntityRef,target:EntityRef)->Option<f32>{
 if h.entity(maid.id())!=Some(maid)||h.entity(target.id())!=Some(target)||maid==target||maid.level(h)!=Some(level)||target.level(h)!=Some(level){return None}
 let l=h.living(maid)?;if l.alive(h)!=Some(true)||h.living(target)?.alive(h)!=Some(true){return None}
 let weapon=l.equipment(h,EquipmentSlot::MainHand);
 if weapon.as_ref().is_some_and(|s|matches!(s.item().id(h).as_str(),"minecraft:bow"|"minecraft:crossbow")){return None}
 let speed=attack_speed(h,maid,weapon.as_ref());
 if !reserve(h,level,maid,speed){return None}
 let kind=target.kind(h)?.id(h);let damage=inv::attack_damage_of(h,maid,&kind);
 if !damage.is_finite()||damage<=0.{return None}
 rig::attack(h,maid);
 if target.hurt(h,"minecraft:mob_attack",damage,Some(maid),Some(maid))!=Some(true){return None}
 // Damage hooks can replace the held item; debit only the exact stack which attacked.
 if let Some(weapon)=weapon{
  if let Some(living)=h.living(maid){
   if living.equipment(h,EquipmentSlot::MainHand).as_ref()==Some(&weapon){
    let cost=durability_cost(&weapon.item().id(h));
    if let Ok(next)=weapon.hurt_and_break(h,level,cost,None){
     if next.as_ref()!=Some(&weapon){let _=living.set_equipment(h,EquipmentSlot::MainHand,next);}
    }
   }
  }
 }
 Some(damage)
}
fn enemy(h:&dyn ServerHost,e:EntityRef)->bool{
 let Some(k)=e.kind(h)else{return false};let id=k.id(h);
 id!=super::MAID&&id!="minecraft:player"&&(k.category(h)==Some(MobCategory::Monster)||h.entity_type_is_enemy(&id)||super::hostile(&id))
}
fn d2(a:[f64;3],b:[f64;3])->f64{(0..3).map(|i|(a[i]-b[i]).powi(2)).sum()}
fn valid(h:&mut dyn ServerHost,level:LevelRef,s:Engagement,blocked:&HashSet<u32>)->Option<([f64;3],[f64;3])>{
 let now=level.game_time(h)?;
 if now<s.refreshed||now.saturating_sub(s.refreshed)>15||blocked.contains(&s.maid.id()){return None}
 if h.entity(s.maid.id())!=Some(s.maid)||s.maid.uuid(h)!=Some(s.maid_uuid)||s.maid.level(h)!=Some(level)||s.maid.kind(h)?.id(h)!=super::MAID||super::owner_id(h,s.maid.id())!=Some(s.owner){return None}
 if super::waiting(h,s.maid.id())||inv::standing(h,s.maid.id())||inv::work_mode(h,s.maid.id())!=s.work||(!inv::attacking(h,s.maid.id())&&s.work!=23){return None}
 if inv::favor_level(inv::favor(h,s.maid.id()))<super::maid_work::required_level(s.work){return None}
 if h.entity(s.target.id())!=Some(s.target)||s.target.uuid(h)!=Some(s.target_uuid)||s.target.level(h)!=Some(level)||!enemy(h,s.target)||h.living(s.target)?.alive(h)!=Some(true){return None}
 let a=s.maid.position(h)?;let b=s.target.position(h)?;
 if d2(a,b)>144.||!d2(a,b).is_finite(){return None}
 if s.work==23{
  let owner=h.player(s.owner)?;if owner.level(h)!=Some(level){return None}
  let o=owner.entity().position(h)?;if d2(o,a)>144.||d2(o,b)>64.{return None}
 }
 Some((a,b))
}
pub fn tick(h:&mut dyn ServerHost,level:LevelRef,blocked:&HashSet<u32>){
 let Some(dim)=level.dimension().id(h)else{return};
 // A copy of only existing active brains, never a new full-level scan.
 let pending:Vec<_>=brains().values().filter(|b|b.dim==dim).filter_map(|b|b.active).collect();
 for s in pending{
  let Some((a,b))=valid(h,level,s,blocked)else{cancel(s.maid.id());continue};
  let reach=3.+inv::favor_reach_of(h,s.maid);
  if d2(a,b)>reach*reach||!combat_visible(h,level,s.maid,s.target){continue}
  // Preserve the attacking sword's sweep enchant even if this hit breaks it.
  let ratio=sweeping_ratio(h,s.maid);
  let Some(damage)=strike(h,level,s.maid,s.target)else{continue};
  if let Some(ratio)=ratio{
   let sweep=1.+ratio*damage;let r=inv::favor_sweep_of(h,s.maid);let hw=0.4+r;let hh=(r/4.).max(0.25);
   if let Some(list)=level.entities_in(h,[b[0]-hw,b[1]-0.9-hh,b[2]-hw],[b[0]+hw,b[1]+0.9+hh,b[2]+hw]){
    for other in list{
     if other==s.maid||other==s.target||other.level(h)!=Some(level)||!enemy(h,other)||h.living(other).and_then(|l|l.alive(h))!=Some(true){continue}
     let _=other.hurt(h,"minecraft:mob_attack",sweep,Some(s.maid),Some(s.maid));
    }
   }
   s.maid.play_sound(h,"minecraft:entity.player.attack.sweep",0.8,1.);
   if let Some(key)=s.sweep{level.send_particles(h,&ParticleOptions::simple(key),None,[b[0],b[1]+1.,b[2]],[r.max(0.8),0.3,r.max(0.8)],0.05,14);}
  }
 }
}

#[test]
fn source_speed_and_durability_rules(){
 assert_eq!(cooldown_ticks(4.),5);assert_eq!(cooldown_ticks(1.6),12);assert_eq!(cooldown_ticks(0.9),22);
 assert_eq!(cooldown_ticks(0.),20);assert_eq!(cooldown_ticks(f64::NAN),20);
 assert_eq!(cooldown_ticks(100.),1);
 assert_eq!(durability_cost("minecraft:diamond_sword"),1);assert_eq!(durability_cost("minecraft:iron_axe"),2);
 assert!((4.+fallback_offset("minecraft:iron_sword")-1.6).abs()<1e-6);
}
#[test]
fn cooldown_survives_retarget_but_not_reused_identity_or_rewound_world(){
 let mut m=HashMap::new();
 touch(&mut m,1,9,"overworld".into(),100).next=112;
 assert_eq!(touch(&mut m,1,9,"overworld".into(),105).next,112);
 assert_eq!(touch(&mut m,1,9,"overworld".into(),90).next,90);
 assert_eq!(touch(&mut m,1,10,"overworld".into(),101).next,101);
}
