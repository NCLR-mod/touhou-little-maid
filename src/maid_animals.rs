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

// Owner feeding: TaskFeedOwner / MaidFeedOwnerTask at the original 1.20
// source commit 8a3ac5e. Do not feed harmful/unknown consumable effects.
#[derive(Clone,Copy,Debug,PartialEq,Eq,PartialOrd,Ord)]
enum FeedPriority{Lowest,Low,High,Treatment}
#[derive(Clone,Copy,Debug,Default)]
struct OwnerNeeds{hunger:i32,dying:bool,poison:bool,harmful_long:bool}
#[derive(Clone,Copy,Debug,Default)]
struct ConsumePlan{count:usize,clears:bool,removes_poison:bool}
fn feeding_priority(name:&str,nutrition:i32,ctx:OwnerNeeds,plan:ConsumePlan)->Option<FeedPriority>{
 if name=="minecraft:milk_bucket"{return (ctx.harmful_long&&plan.clears).then_some(FeedPriority::Treatment)}
 if name=="minecraft:honey_bottle"&&ctx.poison&&plan.removes_poison{return Some(FeedPriority::Treatment)}
 if name=="minecraft:golden_apple"{return ctx.dying.then_some(FeedPriority::Treatment)}
 if nutrition<=0{return None}
 if ctx.hunger>0{return Some(if nutrition>=ctx.hunger{FeedPriority::High}else{FeedPriority::Low})}
 ctx.dying.then_some(FeedPriority::Lowest)
}
fn canonical_name(raw:&str)->String{
 if let Some(s)=raw.strip_prefix(':'){format!("minecraft:{s}")}else if raw.contains(':'){raw.to_owned()}else{format!("minecraft:{raw}")}
}
fn tag_text(t:Option<&Tag>)->Option<String>{match t?{Tag::String(s)=>Some(s.to_string_lossy()),_=>None}}
fn parse_consume_plan(value:Option<&Tag>,name:&str,mut category:impl FnMut(&str)->Option<EffectCategory>)->Option<ConsumePlan>{
 let Some(value)=value else{return Some(ConsumePlan::default())};
 let Tag::Compound(c)=value else{return None};
 let Some(effects)=c.get(&"on_consume_effects".into())else{return Some(ConsumePlan::default())};
 let Tag::List(effects)=effects else{return None};
 if effects.len()>32{return None}
 let mut out=ConsumePlan::default();
 for effect in effects{
  let Tag::Compound(d)=effect else{return None};
  let kind=canonical_name(&tag_text(d.get(&"type".into()))?);
  match kind.as_str(){
   "minecraft:apply_effects"=>{
    let Tag::List(list)=d.get(&"effects".into())? else{return None};
    if list.len()>32{return None}
    for e in list{
     let Tag::Compound(e)=e else{return None};
     let id=canonical_name(&tag_text(e.get(&"id".into()))?);
     if !matches!(category(&id),Some(EffectCategory::Beneficial|EffectCategory::Neutral)){return None}
    }
   }
   "minecraft:clear_all_effects" if name=="minecraft:milk_bucket"=>out.clears=true,
   "minecraft:remove_effects"=>{
    let ids=match d.get(&"effects".into())?{
     Tag::String(s)=>vec![s.to_string_lossy()],
     Tag::List(list)=>list.iter().map(|t|tag_text(Some(t))).collect::<Option<Vec<_>>>()?,
     _=>return None
    };
    if ids.len()>32{return None}
    for id in ids{let id=canonical_name(&id);category(&id)?;if id=="minecraft:poison"{out.removes_poison=true}}
   }
   "minecraft:teleport_randomly" if name=="minecraft:chorus_fruit"=>{},
   "minecraft:play_sound"=>{tag_text(d.get(&"sound".into()))?;}
   // Native mod-defined or unsupported effects may be arbitrary. Do not
   // consume unknown items on behalf of the owner or mismatch native indices.
   _=>return None
  }
  out.count+=1;
 }
 Some(out)
}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
enum FoodPlace{Hand(EquipmentSlot),Bag(usize)}
struct OwnerFood{place:FoodPlace,stack:ItemStack,priority:FeedPriority,nutrition:i32,saturation:f32,plan:ConsumePlan,remainder:Option<ItemStack>,sound:String}
fn numeric(t:Option<&Tag>)->Option<f32>{
 match t?{Tag::Float(x)=>Some(f32::from_bits(*x)),Tag::Double(x)=>Some(f64::from_bits(*x)as f32),Tag::Int(x)=>Some(*x as f32),Tag::Byte(x)=>Some(*x as f32),Tag::Short(x)=>Some(*x as f32),_=>None}
}
fn owner_food(host:&dyn Host,place:FoodPlace,stack:ItemStack,ctx:OwnerNeeds)->Option<OwnerFood>{
 let name=stack.item().id(host);
 let resource=ItemResource::of(&stack);
 let consumable_id=ComponentId::new("minecraft:consumable")?;
 let consumable=resource.value(host,&consumable_id);
 // NCLR apply_consume_effect presently indexes the *loaded item's default*
 // consumable, not a stack's overridden component; avoid indexing a patch.
 if consumable!=host.item_default_component(stack.item(),"minecraft:consumable"){return None}
 let plan=parse_consume_plan(consumable.as_ref(),&name,|id|host.effect_key(id)?.category(host))?;
 let (nutrition,saturation)=match resource.value(host,&ComponentId::new("minecraft:food")?){
  Some(Tag::Compound(food))=>{
   let n=numeric(food.get(&"nutrition".into()))?;let sat=numeric(food.get(&"saturation".into()))?;
   if !n.is_finite()||n<=0.||n>20.||n.fract()!=0.||!sat.is_finite()||sat<0.{return None}
   (n as i32,sat/(n*2.))
  }
  None if name=="minecraft:milk_bucket"=>(0,0.),
  _=>return None,
 };
 let priority=feeding_priority(&name,nutrition,ctx,plan)?;
 let remainder=match resource.value(host,&ComponentId::new("minecraft:use_remainder")?){
  Some(Tag::Compound(d))=>Some(ItemStack::from_nbt(host,&d)?),
  Some(Tag::String(id))=>Some(ItemStack::of(host.item_key(&Identifier::parse_namespaced(&canonical_name(&id.to_string_lossy()))?)?)),
  Some(_)=>return None,
  None=>match name.as_str(){
   "minecraft:milk_bucket"=>Some(ItemStack::of(host.item_key(&Identifier::parse_namespaced("minecraft:bucket")?)?)),
   "minecraft:honey_bottle"=>Some(ItemStack::of(host.item_key(&Identifier::parse_namespaced("minecraft:glass_bottle")?)?)),
   _=>None
  },
 };
 let sound=match consumable.as_ref(){
  Some(Tag::Compound(d))=>match d.get(&"sound".into()){
   Some(Tag::String(t))=>Some(t.to_string_lossy()),
   Some(Tag::Compound(t))=>tag_text(t.get(&"sound_id".into())),
   _=>None,
  },
  _=>None
 }.unwrap_or_else(||if matches!(name.as_str(),"minecraft:milk_bucket"|"minecraft:honey_bottle"){"minecraft:entity.generic.drink".into()}else{"minecraft:entity.generic.eat".into()});
 Some(OwnerFood{place,stack,priority,nutrition,saturation,plan,remainder,sound})
}
fn take_owner_food(host:&mut dyn ServerHost,maid:EntityRef,choice:&OwnerFood)->Option<ItemStack>{
 let before=&choice.stack;let mut one=before.clone();one.set_count(1).ok()?;
 match choice.place{
  FoodPlace::Hand(slot)=>{
   let living=host.living(maid)?;if living.equipment(host,slot).as_ref()!=Some(before){return None}
   let after=if before.count()>1{let mut s=before.clone();s.set_count(before.count()-1).ok()?;Some(s)}else{None};
   if living.set_equipment(host,slot,after)!=Ok(true){return None}
  }
  FoodPlace::Bag(slot)=>{
   let mut d=inv::storage(host,maid.id()).ok()?;let cap=inv::local_capacity(host,&d);
   if !inv::bag_indices(cap).any(|i|i==slot)||inv::peek(&d,slot).as_ref()!=Some(before){return None}
   let (r,n)=d.get(slot)?.clone()?;d[slot]=if n>1{Some((r,n-1))}else{None};
   inv::BAG.set(host,Holder::Entity(maid.id()),d).ok()?;
  }
 }
 Some(one)
}
fn return_owner_food(host:&mut dyn ServerHost,level:LevelRef,maid:EntityRef,at:[f64;3],place:FoodPlace,stack:ItemStack){
 // Like the original finishUsingItem, prefer the just-freed source slot for
 // a remainder. Never overwrite a new stack; use other bag slots or drop.
 match place{
  FoodPlace::Hand(slot)=>{if let Some(l)=host.living(maid){if l.equipment(host,slot).is_none()&&l.set_equipment(host,slot,Some(stack.clone()))==Ok(true){return}}}
  FoodPlace::Bag(slot)=>{
   if let Ok(mut data)=inv::storage(host,maid.id()){
    let cap=inv::local_capacity(host,&data);
    if inv::bag_indices(cap).any(|i|i==slot)&&inv::peek(&data,slot).is_none(){
     if data.len()<=slot{data.resize(slot+1,None);}
     data[slot]=Some((ItemResource::of(&stack),stack.count()));
     if inv::BAG.set(host,Holder::Entity(maid.id()),data).is_ok(){return}
    }
   }
  }
 }
 let at=maid.position(host).unwrap_or(at);give(host,level,maid,at,stack);
}
pub fn feed_owner(host:&mut dyn ServerHost,level:LevelRef,maid:EntityRef,owner:u128,home:Option<[f64;3]>)->bool {
 let Some(player)=host.player(owner)else{return false};
 if player.level(host)!=Some(level)||maid.level(host)!=Some(level)||player.is_spectator(host)!=Some(false){return false}
 let Some(target)=host.living(player.entity())else{return false};
 let (Some(hp),Some(max),Some(food),Some(active))=(target.health(host),target.max_health(host),player.food(host),target.effects(host))else{return false};
 if !hp.is_finite()||!max.is_finite()||hp<=0.||max<=0.{return false}
 let ctx=OwnerNeeds{hunger:(20-food.level).clamp(0,20),dying:hp*2.<max,poison:active.iter().any(|e|e.id.id(host)=="minecraft:poison"),harmful_long:active.iter().any(|e|e.duration>60&&e.id.category(host)==Some(EffectCategory::Harmful))};
 if ctx.hunger==0&&!ctx.dying&&!ctx.poison&&!ctx.harmful_long{return false}
 let (Some(a),Some(b))=(maid.position(host),player.entity().position(host))else{return false};
 if !inv::home_allows(home,b){return false}
 let mut best:Option<OwnerFood>=None;
 let mut consider=|candidate:Option<OwnerFood>|{
  if let Some(next)=candidate{if best.as_ref().is_none_or(|old|next.priority>old.priority){best=Some(next)}}
 };
 if let Some(l)=host.living(maid){
  for slot in [EquipmentSlot::MainHand,EquipmentSlot::OffHand]{if let Some(s)=l.equipment(host,slot){consider(owner_food(host,FoodPlace::Hand(slot),s,ctx));}}
 }
 if let Ok(data)=inv::storage(host,maid.id()){
  for slot in inv::bag_indices(inv::local_capacity(host,&data)){
   if let Some(s)=inv::peek(&data,slot){consider(owner_food(host,FoodPlace::Bag(slot),s,ctx));}
  }
 }
 let Some(choice)=best else{return false};
 let d=(0..3).map(|i|(a[i]-b[i]).powi(2)).sum::<f64>();
 if d>=144.&&home.is_none(){return false} // retain normal long-distance owner follow/teleport
 if d>=4.||level.line_of_sight(host,[a[0],a[1]+1.3,a[2]],[b[0],b[1]+1.,b[2]])!=Some(true){
  if let Some(mob)=host.mob(maid){let _=mob.move_to(host,b,0.6);return true}return false
 }
 if let Some(mob)=host.mob(maid){mob.stop(host);}
 let Some(one)=take_owner_food(host,maid,&choice)else{return false};
 // A failed first transaction can be refunded. Once nutrition or a native
 // effect is actually attempted successfully, never refund a consumed item.
 let mut accepted=false;
 if choice.nutrition>0 {
  if !player.feed(host,choice.nutrition,choice.saturation){return_owner_food(host,level,maid,a,choice.place,one);return false}
  accepted=true;
 }
 for i in 0..choice.plan.count{if target.apply_consume_effect(host,&one,i).ok().flatten().is_some(){accepted=true;}}
 if !accepted{return_owner_food(host,level,maid,a,choice.place,one);return false}
 if let Some(remainder)=choice.remainder{return_owner_food(host,level,maid,a,choice.place,remainder);}
 if let Some(l)=host.living(maid){let _=l.swing(host,Hand::Main,true);}
 player.entity().play_sound(host,&choice.sound,0.8,1.);
 true
}

#[test]fn feeding_priority_handles_poison_hunger_and_low_health(){
 let calm=OwnerNeeds::default();let hungry=OwnerNeeds{hunger:6,..calm};let dying=OwnerNeeds{dying:true,..calm};
 let milk=ConsumePlan{count:1,clears:true,..ConsumePlan::default()};
 let honey=ConsumePlan{count:1,removes_poison:true,..ConsumePlan::default()};
 assert_eq!(feeding_priority("minecraft:milk_bucket",0,OwnerNeeds{harmful_long:true,..calm},milk),Some(FeedPriority::Treatment));
 assert_eq!(feeding_priority("minecraft:milk_bucket",0,calm,milk),None);
 assert_eq!(feeding_priority("minecraft:honey_bottle",6,OwnerNeeds{poison:true,..calm},honey),Some(FeedPriority::Treatment));
 assert_eq!(feeding_priority("minecraft:honey_bottle",6,calm,honey),None);
 assert_eq!(feeding_priority("minecraft:golden_apple",4,dying,ConsumePlan::default()),Some(FeedPriority::Treatment));
 assert_eq!(feeding_priority("minecraft:golden_apple",4,hungry,ConsumePlan::default()),None);
 assert_eq!(feeding_priority("minecraft:cooked_beef",8,hungry,ConsumePlan::default()),Some(FeedPriority::High));
 assert_eq!(feeding_priority("minecraft:bread",5,hungry,ConsumePlan::default()),Some(FeedPriority::Low));
 assert_eq!(feeding_priority("minecraft:bread",5,dying,ConsumePlan::default()),Some(FeedPriority::Lowest));
 assert!(feeding_priority("minecraft:honey_bottle",6,OwnerNeeds{poison:true,hunger:4,..calm},honey)>feeding_priority("minecraft:cooked_beef",8,hungry,ConsumePlan::default()));
}
#[test]fn feeding_consumable_plan_rejects_harmful_and_unknown_effects(){
 let c=|kind:&str|match kind{"minecraft:poison"=>Some(EffectCategory::Harmful),"minecraft:regeneration"=>Some(EffectCategory::Beneficial),_=>None};
 let effect=|id:&str|Tag::Compound([("type".into(),Tag::String("minecraft:apply_effects".into())),("effects".into(),Tag::List(vec![Tag::Compound([("id".into(),Tag::String(id.into()))].into())]))].into());
 let cons=|v:Vec<Tag>|Tag::Compound([("on_consume_effects".into(),Tag::List(v))].into());
 assert!(parse_consume_plan(Some(&cons(vec![effect("poison")])),"minecraft:rotten_flesh",c).is_none());
 assert!(parse_consume_plan(Some(&cons(vec![effect("example:unknown")])),"example:unsafe",c).is_none());
 assert_eq!(parse_consume_plan(Some(&cons(vec![effect("regeneration")])),"minecraft:golden_apple",c).unwrap().count,1);
 let honey=cons(vec![Tag::Compound([("type".into(),Tag::String("minecraft:remove_effects".into())),("effects".into(),Tag::String("minecraft:poison".into()))].into())]);
 assert!(parse_consume_plan(Some(&honey),"minecraft:honey_bottle",c).unwrap().removes_poison);
 let milk=cons(vec![Tag::Compound([("type".into(),Tag::String("minecraft:clear_all_effects".into()))].into())]);
 assert!(parse_consume_plan(Some(&milk),"minecraft:milk_bucket",c).unwrap().clears);
 assert!(parse_consume_plan(Some(&milk),"example:suspicious",c).is_none());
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
