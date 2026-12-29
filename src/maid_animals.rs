//! Animal care and owner feeding tasks.
use mod_api::*;
use super::maid_inventory as inv;

fn number(t:Option<&Tag>)->i32 {
 match t {Some(Tag::Byte(n))=>*n as i32,Some(Tag::Short(n))=>*n as i32,Some(Tag::Int(n))=>*n,_=>0}
}
fn main_hand(host:&mut dyn ServerHost,e:EntityRef)->Option<ItemStack>{
 host.living(e)?.equipment(host,EquipmentSlot::MainHand)
}
fn food_for(kind:&str)->&'static [&'static str] {
 match kind {
  "minecraft:cow"|"minecraft:mooshroom"|"minecraft:sheep"|"minecraft:goat"=>&["minecraft:wheat"],
  "minecraft:pig"=>&["minecraft:carrot","minecraft:potato","minecraft:beetroot"],
  "minecraft:chicken"=>&["minecraft:wheat_seeds","minecraft:beetroot_seeds","minecraft:melon_seeds","minecraft:pumpkin_seeds"],
  "minecraft:rabbit"=>&["minecraft:carrot","minecraft:golden_carrot","minecraft:dandelion"],
  _=>&[]
 }
}
// Candidate filter only: the native Shearable operation is authoritative.
fn shear_candidate(kind:&str,age:i32,sheared:bool,pumpkin:bool)->bool{
 match kind{
  "minecraft:sheep"=>age>=0&&!sheared,
  "minecraft:mooshroom"=>age>=0,
  "minecraft:snow_golem"=>pumpkin,
  "minecraft:bogged"=>!sheared,
  _=>false
 }
}
fn available_food(host:&mut dyn ServerHost,maid:EntityRef,kind:&str)->Option<&'static str>{
 food_for(kind).iter().copied().find(|f|inv::pack_has(host,maid.id(),f))
}
/// 原版 MaidConfig.FEED_ANIMAL_MAX_NUMBER 默认 50，攻击阈值是上限 - 2。
pub const FEED_MAX:i64=50;
const FEED_ATTACK:i64=FEED_MAX-2;
/// 原版按 instanceof Animal 计数，这里贴近地列出会走繁殖的动物。
const ANIMALS:&[&str]=&["minecraft:wolf","minecraft:cat","minecraft:ocelot","minecraft:fox","minecraft:horse","minecraft:donkey","minecraft:mule","minecraft:llama","minecraft:trader_llama","minecraft:panda","minecraft:bee","minecraft:turtle","minecraft:polar_bear","minecraft:hoglin","minecraft:strider","minecraft:axolotl","minecraft:frog","minecraft:camel","minecraft:sniffer","minecraft:armadillo","minecraft:parrot"];
fn is_animal(kind:&str)->bool {!food_for(kind).is_empty()||ANIMALS.contains(&kind)}
/// 原版 hasAssaultWeapon：主手属性里有 attack_damage，工具与剑斧都算。
fn has_weapon(host:&mut dyn ServerHost,maid:EntityRef)->bool {
 main_hand(host,maid).is_some_and(|s|{
  let id=s.item().id(host);
  id.ends_with("_sword")||id.ends_with("_axe")||id.ends_with("_pickaxe")||id.ends_with("_shovel")||id.ends_with("_hoe")
   ||id=="minecraft:trident"||id=="minecraft:mace"
 })
}
/// 女仆工作区内（这里取 8 格）存活动物数量，对应原版 isWithinRestriction 的计数。
pub fn count(host:&mut dyn ServerHost,level:LevelRef,maid:EntityRef,home:Option<[f64;3]>)->i64 {
 let Some(at)=maid.position(host)else{return 0};
 let Some(near)=level.entities_in(host,at.map(|x|x-8.),at.map(|x|x+8.))else{return 0};
 let mut n=0;
 for e in near {
  if e==maid||!e.kind(host).is_some_and(|k|is_animal(&k.id(host))){continue}
  if !host.living(e).is_some_and(|l|l.alive(host)==Some(true)){continue}
  if !inside_visible(host,level,maid,e,home){continue}
  n+=1;
 }
 n
}
pub fn ready(host:&mut dyn ServerHost,maid:EntityRef,mode:usize)->bool {
 match mode {
  11=>main_hand(host,maid).is_some_and(|s|s.item().id(host)=="minecraft:shears"),
  17=>inv::pack_has(host,maid.id(),"minecraft:bucket"),
  16|19=>true,
  _=>false
 }
}
fn inside_visible(h:&dyn ServerHost,level:LevelRef,maid:EntityRef,target:EntityRef,home:Option<[f64;3]>)->bool{
 if target==maid||target.level(h)!=Some(level)||maid.level(h)!=Some(level){return false}
 let (Some(a),Some(b))=(maid.position(h),target.position(h))else{return false};
 if !inv::home_allows(home,b)||(0..3).map(|i|(a[i]-b[i]).powi(2)).sum::<f64>()>64.{return false}
 super::combat_visible(h,level,maid,target)
}
pub fn eligible(host:&mut dyn ServerHost,level:LevelRef,maid:EntityRef,target:EntityRef,mode:usize,home:Option<[f64;3]>)->bool {
 if !inside_visible(host,level,maid,target,home){return false}
 let Some(kind)=target.kind(host).map(|k|k.id(host))else{return false};
 if !match mode {
  11=>matches!(kind.as_str(),"minecraft:sheep"|"minecraft:mooshroom"|"minecraft:snow_golem"|"minecraft:bogged"),
  17=>matches!(kind.as_str(),"minecraft:cow"|"minecraft:mooshroom"),
  19=>!food_for(&kind).is_empty(),
  _=>false
 } {return false}
 let Some(l)=host.living(target)else{return false};
 if l.alive(host)!=Some(true){return false}
 let Some(nbt)=target.nbt(host)else{return false};
 let age=number(nbt.get(&"Age".into()));
 if mode!=11&&age!=0{return false}
 match mode {
  11=>shear_candidate(&kind,age,number(nbt.get(&"Sheared".into()))!=0||number(nbt.get(&"sheared".into()))!=0,number(nbt.get(&"Pumpkin".into()))!=0),
  17=>true,
  19=>number(nbt.get(&"InLove".into()))==0 && available_food(host,maid,&kind).is_some(),
  _=>false
 }
}
pub fn find(host:&mut dyn ServerHost,level:LevelRef,maid:EntityRef,mode:usize,home:Option<[f64;3]>)->Option<EntityRef>{
 if mode==19 {
  // 数量到上限就不再找目标；只有逼近上限且手里有武器时才继续（转为击杀控量）。
  let n=count(host,level,maid,home);
  if n>=FEED_MAX && !(n>=FEED_ATTACK && has_weapon(host,maid)) {return None}
 }
 let at=maid.position(host)?;
 let near=level.entities_in(host,at.map(|x|x-8.),at.map(|x|x+8.))?;
 let mut best=None;let mut distance=f64::MAX;
 for e in near {
  if e==maid{continue}
  let Some(p)=e.position(host)else{continue};
  let d=(p[0]-at[0]).powi(2)+(p[1]-at[1]).powi(2)+(p[2]-at[2]).powi(2);
  if d<distance && eligible(host,level,maid,e,mode,home) {best=Some(e);distance=d;}
 }
 best
}
fn give(host:&mut dyn ServerHost,level:LevelRef,maid:EntityRef,at:[f64;3],stack:ItemStack) {
 if let Some(s)=inv::store_loot(host,maid,stack){let _=level.spawn_item(host,at[0],at[1]+0.5,at[2],s,10);}
}
pub fn act(host:&mut dyn ServerHost,level:LevelRef,maid:EntityRef,target:EntityRef,mode:usize,home:Option<[f64;3]>)->bool {
 if !ready(host,maid,mode)||!eligible(host,level,maid,target,mode,home){return false}
 let Some(at)=target.position(host)else{return false};
 match mode {
  11=>{
   let Some(tool)=main_hand(host,maid).filter(|s|s.item().id(host)=="minecraft:shears")else{return false};
   let Some(mob)=host.mob(target)else{return false};
   // Actual vanilla shearing handles random drops, sound and state/conversion.
   // Do not merge NBT or invent wool; native drops at the mob like the source.
   if !mob.shear(host){return false}
   if let Some(living)=host.living(maid){
    if living.equipment(host,EquipmentSlot::MainHand).as_ref()==Some(&tool){
     if let Ok(next)=tool.hurt_and_break(host,level,1,None){
      if next.as_ref()!=Some(&tool){let _=living.set_equipment(host,EquipmentSlot::MainHand,next);}
     }
    }
   }
  }
  17=>{
   let Some(key)=Identifier::parse_namespaced("minecraft:milk_bucket").and_then(|k|host.item_key(&k))else{return false};
   let Some(_bucket)=inv::pack_take_one(host,maid.id(),"minecraft:bucket")else{return false};
   let milk=ItemStack::of(key);
   give(host,level,maid,at,milk);
   target.play_sound(host,"minecraft:entity.cow.milk",0.8,1.);
  }
  19=>{
   // 原版 TaskFeedAnimal 优先级 6 的攻击分支：动物数量逼近上限、主手有武器时击杀成年可发情动物控量。
   let n=count(host,level,maid,home);
   if n>=FEED_ATTACK && has_weapon(host,maid) {
    if super::melee::strike(host,level,maid,target).is_some(){maid.play_sound(host,"minecraft:entity.player.attack.strong",0.7,1.);return true} return false
   }
   if n>=FEED_MAX {return false}
   let Some(kind)=target.kind(host).map(|k|k.id(host))else{return false};
   let Some(food)=available_food(host,maid,&kind)else{return false};
   let Some(stack)=inv::pack_take_one(host,maid.id(),food)else{return false};
   if !target.merge_nbt(host,[("InLove".into(),Tag::Int(600))].into()){
    let _=inv::store_loot(host,maid,stack);return false
   }
   target.play_sound(host,"minecraft:entity.generic.eat",0.7,1.);
  }
  _=>return false
 }
 true
}

pub fn feed_owner(host:&mut dyn ServerHost,maid:EntityRef,owner:u128)->bool {
 let Some(player)=host.player(owner)else{return false};
 if player.needs_food(host)!=Some(true){return false}
 let (Some(a),Some(b))=(maid.position(host),player.entity().position(host))else{return false};
 if (a[0]-b[0]).powi(2)+(a[1]-b[1]).powi(2)+(a[2]-b[2]).powi(2)>9.{return false}
 let Some((name,n,sat))=inv::pack_food(host,maid.id())else{return false};
 let Some(stack)=inv::pack_take_one(host,maid.id(),&name)else{return false};
 if !player.feed(host,n,sat){let _=inv::store_loot(host,maid,stack);return false}
 maid.play_sound(host,"minecraft:entity.generic.eat",0.8,1.);
 true
}

#[test]fn shear_candidates_match_native_species_and_age(){
 assert!(shear_candidate("minecraft:sheep",120,false,false)); // adult breeding cooldown
 assert!(!shear_candidate("minecraft:sheep",-1,false,false));
 assert!(!shear_candidate("minecraft:sheep",0,true,false));
 assert!(shear_candidate("minecraft:mooshroom",0,false,false));
 assert!(!shear_candidate("minecraft:mooshroom",-1,false,false));
 assert!(shear_candidate("minecraft:snow_golem",0,false,true));
 assert!(!shear_candidate("minecraft:snow_golem",0,false,false));
 assert!(shear_candidate("minecraft:bogged",0,false,false));
 assert!(!shear_candidate("minecraft:bogged",0,true,false));
 assert!(!shear_candidate("minecraft:cow",0,false,false));
}
