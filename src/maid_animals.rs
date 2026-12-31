//! Animal care and owner feeding tasks.
use mod_api::*;
use super::maid_inventory as inv;

fn number(t:Option<&Tag>)->i32 {
 match t {Some(Tag::Byte(n))=>*n as i32,Some(Tag::Short(n))=>*n as i32,Some(Tag::Int(n))=>*n,_=>0}
}
fn main_hand(host:&mut dyn ServerHost,e:EntityRef)->Option<ItemStack>{
 host.living(e)?.equipment(host,EquipmentSlot::MainHand)
}
// Original TaskMilk/MaidMilkTask and MaidFeedAnimalTask, pinned 8a3ac5e.
// Read the exact registered native animal-food tags, not item-name suffixes.
fn food_tag(kind:&str)->Option<&'static str>{
 Some(match kind{
  "minecraft:cow"|"minecraft:mooshroom"=>"minecraft:cow_food",
  "minecraft:sheep"=>"minecraft:sheep_food",
  "minecraft:goat"=>"minecraft:goat_food",
  "minecraft:pig"=>"minecraft:pig_food",
  "minecraft:chicken"=>"minecraft:chicken_food",
  "minecraft:rabbit"=>"minecraft:rabbit_food",
  _=>return None
 })
}
const HAND_SLOTS:[EquipmentSlot;2]=[EquipmentSlot::MainHand,EquipmentSlot::OffHand];
type StockCells=Vec<(FoodPlace,Option<ItemStack>)>;
struct Stock{bag:StackList<ItemResource>,cells:StockCells}
fn stock(h:&mut dyn ServerHost,m:EntityRef)->Option<Stock>{
 let bag=inv::storage(h,m.id()).ok()?;let cap=inv::local_capacity(h,&bag);
 let l=h.living(m)?;
 let mut cells:StockCells=inv::bag_indices(cap).map(|i|(FoodPlace::Bag(i),inv::peek(&bag,i))).collect();
 for slot in HAND_SLOTS{cells.push((FoodPlace::Hand(slot),l.equipment(h,slot)));}
 Some(Stock{bag,cells})
}
fn same_cell(a:&Option<ItemStack>,b:&Option<ItemStack>)->bool{
 match(a,b){(None,None)=>true,(Some(a),Some(b))=>a.count()==b.count()&&ItemResource::of(a).matches(b),_=>false}
}
fn one_less(s:&ItemStack)->Option<Option<ItemStack>>{
 if s.count()==0{return None}
 if s.count()==1{return Some(None)}
 let mut next=s.clone();next.set_count(s.count()-1).ok()?;Some(Some(next))
}
// The original requires an empty slot BEFORE the task starts, and inserts
// into the first empty cell AFTER shrinking the first bucket (bag then hands).
fn milk_indices<T>(cells:&[Option<(T,u32)>],is_bucket:impl Fn(&T)->bool)->Option<(usize,usize)>{
 if !cells.iter().any(Option::is_none){return None}
 let src=cells.iter().position(|s|s.as_ref().is_some_and(|(v,n)|*n>0&&is_bucket(v)))?;
 let dst=cells.iter().enumerate().position(|(i,s)|s.is_none()||
  (i==src&&s.as_ref().is_some_and(|(_,n)|*n==1)))?;
 Some((src,dst))
}
fn milk_plan(h:&mut dyn ServerHost,m:EntityRef)->Option<(Stock,StockCells)>{
 let before=stock(h,m)?;
 let bucket=Identifier::parse_namespaced("minecraft:bucket").and_then(|id|h.item_key(&id))?;
 let items:Vec<_>=before.cells.iter().map(|(_,s)|s.as_ref().map(|s|(s.item(),s.count()))).collect();
 let (src,dst)=milk_indices(&items,|id|*id==bucket)?;
 let key=Identifier::parse_namespaced("minecraft:milk_bucket").and_then(|i|h.item_key(&i))?;
 let mut next=before.cells.clone();
 next[src].1=one_less(next[src].1.as_ref()?)?;
 if next[dst].1.is_some(){return None}
 next[dst].1=Some(ItemStack::of(key));
 Some((before,next))
}
// The NCLR attachment writes participate in host.transaction. Living
// equipment writes are immediate; on refusal roll back only our exact writes.
fn commit_stock(h:&mut dyn ServerHost,m:EntityRef,before:Stock,next:StockCells)->bool{
 if next.len()!=before.cells.len(){return false}
 let mut bag=before.bag.clone();
 let mut touched_bag=false;
 let mut hands=Vec::new();
 for ((place,old),(dst,new)) in before.cells.iter().zip(&next){
  if place!=dst{return false}if same_cell(old,new){continue}
  match place{
   FoodPlace::Bag(i)=>{if bag.len()<=*i{bag.resize(i+1,None)}bag[*i]=new.as_ref().map(|s|(ItemResource::of(s),s.count()));touched_bag=true;}
   FoodPlace::Hand(slot)=>hands.push((*slot,old.clone(),new.clone()))
  }
 }
 let mut applied:Vec<(EquipmentSlot,Option<ItemStack>,Option<ItemStack>)>=Vec::new();
 let result=h.transaction(|host,_|{
  if host.entity(m.id())!=Some(m)||!inv::storage_unchanged(&inv::storage(host,m.id()).map_err(|_|())?,&before.bag){return Err(())}
  let l=host.living(m).ok_or(())?;
  for (place,old) in &before.cells{if let FoodPlace::Hand(slot)=place{
   if !same_cell(&l.equipment(host,*slot),old){return Err(())}
  }}
  for (slot,old,new) in &hands{
   if l.set_equipment(host,*slot,new.clone())!=Ok(true){return Err(())}
   applied.push((*slot,old.clone(),new.clone()));
   if !same_cell(&l.equipment(host,*slot),new){return Err(())}
  }
  if touched_bag{inv::BAG.set(host,Holder::Entity(m.id()),bag).map_err(|_|())?;}
  Ok::<(),()>(())
 });
 if result.is_err(){
  if let Some(l)=h.living(m){
   for (slot,old,new) in applied.into_iter().rev(){
    if same_cell(&l.equipment(h,slot),&new){let _=l.set_equipment(h,slot,old);}
   }
  }
  return false
 }
 true
}
fn available_food(h:&mut dyn ServerHost,m:EntityRef,kind:&str)->Option<(FoodPlace,ItemStack)>{
 let id=food_tag(kind).and_then(Identifier::parse_namespaced)?;
 let tag=h.tags().key(&id)?;
 let inv=stock(h,m)?;
 inv.cells.into_iter().find_map(|(place,s)|s.filter(|s|s.count()>0&&h.tags().is_in_tag(s.item(),tag)==Some(true)).map(|s|(place,s)))
}
fn breeding_ready(nbt:&Compound)->bool{
 matches!(nbt.get(&"Age".into()),Some(Tag::Int(0)))&&matches!(nbt.get(&"InLove".into()),Some(Tag::Int(0)))
}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]enum FeedAction{Feed,Cull}
fn feed_action(count:i64,armed:bool)->Option<FeedAction>{
 // Original priority 5 feeds below the cap; priority 6 population attack
 // requires count >= cap - 2. With the same eligible target, feeding wins.
 if count<FEED_MAX{Some(FeedAction::Feed)}else if count>=FEED_ATTACK&&armed{Some(FeedAction::Cull)}else{None}
}
fn mainhand_attack_component(tag:Option<&Tag>)->bool{
 let rows=match tag{Some(Tag::Compound(c))=>match c.get(&"modifiers".into()){Some(Tag::List(v))=>v,_=>return false},Some(Tag::List(v))=>v,_=>return false};
 rows.iter().any(|row|{let Tag::Compound(c)=row else{return false};
  matches!(c.get(&"type".into()),Some(Tag::String(s)) if matches!(s.to_string_lossy().as_str(),"minecraft:attack_damage"|"minecraft:generic.attack_damage"))&&
  match c.get(&"slot".into()){None=>true,Some(Tag::String(s))=>matches!(s.to_string_lossy().as_str(),"mainhand"|"hand"|"any"),_=>false}
 })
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
/// 原版 MaidConfig.FEED_ANIMAL_MAX_NUMBER 默认 50，攻击阈值是上限 - 2。
pub const FEED_MAX:i64=50;
const FEED_ATTACK:i64=FEED_MAX-2;
/// 原版按 instanceof Animal 计数，这里贴近地列出会走繁殖的动物。
const ANIMALS:&[&str]=&["minecraft:wolf","minecraft:cat","minecraft:ocelot","minecraft:fox","minecraft:horse","minecraft:donkey","minecraft:mule","minecraft:llama","minecraft:trader_llama","minecraft:panda","minecraft:bee","minecraft:turtle","minecraft:polar_bear","minecraft:hoglin","minecraft:strider","minecraft:axolotl","minecraft:frog","minecraft:camel","minecraft:sniffer","minecraft:armadillo","minecraft:parrot"];
fn is_animal(kind:&str)->bool {food_tag(kind).is_some()||ANIMALS.contains(&kind)}
/// 原版 hasAssaultWeapon：主手属性里有 attack_damage，工具与剑斧都算。
fn has_weapon(host:&mut dyn ServerHost,maid:EntityRef)->bool{
 main_hand(host,maid).is_some_and(|s|{
  ComponentId::new("minecraft:attribute_modifiers").is_some_and(|id|mainhand_attack_component(ItemResource::of(&s).value(host,&id).as_ref()))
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
  17=>milk_plan(host,maid).is_some(),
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
  19=>food_tag(&kind).is_some(),
  _=>false
 } {return false}
 let Some(l)=host.living(target)else{return false};
 if l.alive(host)!=Some(true){return false}
 if mode==17{return l.baby(host)==Some(false)}
 let Some(nbt)=target.nbt(host)else{return false};
 let age=number(nbt.get(&"Age".into()));
 match mode {
  11=>shear_candidate(&kind,age,number(nbt.get(&"Sheared".into()))!=0||number(nbt.get(&"sheared".into()))!=0,number(nbt.get(&"Pumpkin".into()))!=0),
  17=>false, // adult check above
  19=>breeding_ready(&nbt)&&available_food(host,maid,&kind).is_some(),
  _=>false
 }
}
pub fn find(host:&mut dyn ServerHost,level:LevelRef,maid:EntityRef,mode:usize,home:Option<[f64;3]>)->Option<EntityRef>{
 if mode==19 {
  // Feeding is the higher-priority source task below the cap; only otherwise cull.
  let n=count(host,level,maid,home);
  if feed_action(n,has_weapon(host,maid)).is_none(){return None}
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
   let Some((before,after))=milk_plan(host,maid)else{return false};
   if !commit_stock(host,maid,before,after){return false}
   maid.play_sound(host,"minecraft:entity.cow.milk",1.,1.);
  }
  19=>{
   let Some(action)=feed_action(count(host,level,maid,home),has_weapon(host,maid))else{return false};
   if action==FeedAction::Cull{
    if super::melee::strike(host,level,maid,target).is_some(){maid.play_sound(host,"minecraft:entity.player.attack.strong",0.7,1.);return true}return false
   }
   let Some(kind)=target.kind(host).map(|k|k.id(host))else{return false};
   let Some((place,food))=available_food(host,maid,&kind)else{return false};
   let Some(one)=take_food(host,maid,place,&food)else{return false};
   // Native Animal NBT writes are authoritative and the source sets love
   // without a player cause. Refund only if the native operation refused.
   if !target.merge_nbt(host,[("InLove".into(),Tag::Int(600)),("LoveCause".into(),Tag::IntArray(vec![]))].into()){
    return_owner_food(host,level,maid,at,place,one);return false
   }
   // Readback guards the successful animation; an uncertain accepted write
   // cannot be refunded, as that would permit free breeding.
   if !target.nbt(host).is_some_and(|d|matches!(d.get(&"InLove".into()),Some(Tag::Int(n)) if *n>0)){return false}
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
fn take_food(host:&mut dyn ServerHost,maid:EntityRef,place:FoodPlace,before:&ItemStack)->Option<ItemStack>{
 let mut one=before.clone();one.set_count(1).ok()?;
 match place{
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
 let Some(one)=take_food(host,maid,choice.place,&choice.stack)else{return false};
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

#[test]fn milk_requires_space_and_prefers_bag_then_hands(){
 let bucket=|v:&&str|*v=="bucket";
 assert_eq!(milk_indices(&[Some(("bucket",1)),Some(("stone",64))],bucket),None);
 assert_eq!(milk_indices(&[Some(("bucket",1)),None,Some(("bucket",1)),None],bucket),Some((0,0)));
 assert_eq!(milk_indices(&[Some(("bucket",3)),None,Some(("bucket",1)),None],bucket),Some((0,1)));
 assert_eq!(milk_indices(&[Some(("stone",64)),Some(("bucket",3)),None],bucket),Some((1,2)));
 assert_eq!(milk_indices(&[Some(("stone",64)),None,Some(("bucket",1))],bucket),Some((2,1)));
 assert_eq!(milk_indices(&[None,Some(("stone",64)),None],bucket),None);
}
#[test]fn animal_feed_priority_and_real_ready_nbt(){
 assert_eq!(feed_action(48,true),Some(FeedAction::Feed));
 assert_eq!(feed_action(49,true),Some(FeedAction::Feed));
 assert_eq!(feed_action(50,true),Some(FeedAction::Cull));
 assert_eq!(feed_action(50,false),None);
 let nbt=|age,love|[("Age".into(),Tag::Int(age)),("InLove".into(),Tag::Int(love))].into();
 assert!(breeding_ready(&nbt(0,0)));
 assert!(!breeding_ready(&nbt(-1,0)));assert!(!breeding_ready(&nbt(200,0)));assert!(!breeding_ready(&nbt(0,600)));assert!(!breeding_ready(&Compound::new()));
 assert_eq!(food_tag("minecraft:goat"),Some("minecraft:goat_food"));assert!(food_tag("minecraft:wolf").is_none());
}
#[test]fn animal_culling_checks_actual_mainhand_attack_component(){
 let make=|attr:&str,slot:&str|Tag::List(vec![Tag::Compound([("type".into(),Tag::String(attr.into())),("slot".into(),Tag::String(slot.into()))].into())]);
 assert!(mainhand_attack_component(Some(&make("minecraft:attack_damage","mainhand"))));
 assert!(!mainhand_attack_component(Some(&make("minecraft:attack_damage","offhand"))));
 assert!(!mainhand_attack_component(Some(&make("minecraft:armor","mainhand"))));
 assert!(!mainhand_attack_component(None));
}

// Original MaidBreathAirTask (8a3ac5e9): below 100 air, hands before backpack,
// real drinking duration. The official SDK has no potion registry effect list
// or amphibious path finder: support only exact vanilla water-breathing potions.
use std::collections::{HashMap,HashSet};
use std::sync::{LazyLock,Mutex};
struct BreathDrink{
 maid:EntityRef,uuid:u128,owner:u128,level:LevelRef,hand:Hand,slot:EquipmentSlot,
 stack:ItemStack,origin:FoodPlace,borrowed:Option<ItemStack>,start:i64,end:i64,effect_ticks:i32,
}
static BREATH:LazyLock<Mutex<HashMap<u32,BreathDrink>>>=LazyLock::new(||Mutex::new(HashMap::new()));
fn breath_lock()->std::sync::MutexGuard<'static,HashMap<u32,BreathDrink>>{BREATH.lock().unwrap_or_else(|e|e.into_inner())}
pub fn breath_active(id:u32)->bool{breath_lock().contains_key(&id)}
pub fn breath_any()->bool{!breath_lock().is_empty()}
fn breathing_duration(value:&Tag)->Option<i32>{
 let Tag::Compound(c)=value else{return None};
 // An explicit custom effects list may coexist with a base potion. Do not
 // silently discard custom effects or consume an unknown custom potion.
 if let Some(v)=c.get(&"custom_effects".into()){
  if !matches!(v,Tag::List(list) if list.is_empty()){return None}
 }
 match canonical_name(&tag_text(c.get(&"potion".into()))?).as_str(){
  "minecraft:water_breathing"=>Some(3600),
  "minecraft:long_water_breathing"=>Some(9600),
  _=>None,
 }
}
fn breath_potion(h:&dyn Host,s:&ItemStack)->Option<i32>{
 if s.item().id(h)!="minecraft:potion"{return None}
 let r=ItemResource::of(s);
 for key in ["minecraft:consumable","minecraft:use_remainder"]{
  if r.value(h,&ComponentId::new(key)?)!=h.item_default_component(s.item(),key){return None}
 }
 breathing_duration(&r.value(h,&ComponentId::new("minecraft:potion_contents")?)?)
}
fn protected_breath(h:&mut dyn ServerHost,e:EntityRef)->bool{
 inv::has_bauble(h,e.id(),"touhou_little_maid:drown_protect_bauble")||
 h.effect_key("minecraft:water_breathing").and_then(|k|h.living(e)?.effect(h,k)).is_some()
}
fn breath_identity(h:&mut dyn ServerHost,b:&BreathDrink)->bool{
 h.entity(b.maid.id())==Some(b.maid)&&b.maid.uuid(h)==Some(b.uuid)&&b.maid.level(h)==Some(b.level)
}
fn exact_breath_hand(h:&dyn ServerHost,b:&BreathDrink)->bool{
 h.living(b.maid).and_then(|l|l.equipment(h,b.slot)).as_ref()==Some(&b.stack)
}
fn stop_breath_pose(h:&mut dyn ServerHost,b:&BreathDrink){
 if breath_identity(h,b)&&exact_breath_hand(h,b){
  if let Some(l)=h.living(b.maid){if l.used_item_hand(h)==Some(b.hand){let _=l.release_using_item(h);}}
 }
}

// Original MaidBreathAirTask prefers an empty hand, otherwise the offhand.
// Keep the displaced stack in the exact physical bag cell, not an in-memory
// item copy that can be lost on a save. Equipment ItemPlace and BAG are both
// journaled: a refused extract, insert or attachment write rolls back.
fn borrow_potion_count(count:u32,occupied:bool)->bool{count>0&&(!occupied||count==1)}
fn exchange_breath_hand(
 h:&mut dyn ServerHost,e:EntityRef,slot:EquipmentSlot,index:usize,
 before_hand:Option<&ItemStack>,before_bag:&ItemStack,
 after_hand:Option<&ItemStack>,after_bag:Option<&ItemStack>,
)->bool{
 let Some(living)=h.living(e)else{return false};
 let place=ItemPlace::Strict(Box::new(ItemPlace::Equipment{entity:e.id(),slot}));
 h.transaction(|h,tx|{
  let mut data=inv::storage(h,e.id()).map_err(|_|())?;
  let cap=inv::local_capacity(h,&data);
  if !inv::bag_indices(cap).any(|i|i==index)||inv::peek(&data,index).as_ref()!=Some(before_bag)
      ||living.equipment(h,slot).as_ref()!=before_hand||place.stack(h).as_ref()!=before_hand{return Err(())}
  if let Some(old)=before_hand{
   if place.extract(h,tx,&ItemResource::of(old),old.count())!=old.count()||place.stack(h).is_some(){return Err(())}
  }
  if let Some(new)=after_hand{
   if place.insert(h,tx,&ItemResource::of(new),new.count())!=new.count(){return Err(())}
  }
  if place.stack(h).as_ref()!=after_hand||living.equipment(h,slot).as_ref()!=after_hand{return Err(())}
  data[index]=after_bag.map(|v|(ItemResource::of(v),v.count()));
  inv::BAG.set(h,Holder::Entity(e.id()),data).map_err(|_|())?;
  Ok::<(),()>(())
 }).is_ok()
}
fn borrowed_bag_valid(h:&mut dyn ServerHost,b:&BreathDrink)->bool{
 let Some(old)=b.borrowed.as_ref()else{return true};
 let FoodPlace::Bag(index)=b.origin else{return false};
 inv::storage(h,b.maid.id()).is_ok_and(|d|inv::bag_indices(inv::local_capacity(h,&d)).any(|i|i==index)&&inv::peek(&d,index).as_ref()==Some(old))
}
fn restore_breath_bag(h:&mut dyn ServerHost,b:&BreathDrink){
 if !matches!(b.origin,FoodPlace::Bag(_))||!breath_identity(h,b)||!exact_breath_hand(h,b)||h.living(b.maid).and_then(|l|l.alive(h))!=Some(true){return}
 if let Some(old)=b.borrowed.as_ref(){
  if let FoodPlace::Bag(index)=b.origin{let _=exchange_breath_hand(h,b.maid,b.slot,index,Some(&b.stack),old,Some(old),Some(&b.stack));}
  // If the owner or another mod moved either real stack, do not overwrite
  // their work. Both items are still physical inventory, never a hidden copy.
  return
 }
 let Some(at)=b.maid.position(h)else{return};
 if let Some(one)=take_food(h,b.maid,FoodPlace::Hand(b.slot),&b.stack){return_owner_food(h,b.level,b.maid,at,b.origin,one);}
}
fn abort_breath(h:&mut dyn ServerHost,b:&BreathDrink){
 stop_breath_pose(h,b);restore_breath_bag(h,b);
}
pub fn cancel_breath(h:&mut dyn ServerHost,id:u32){
 let b=breath_lock().remove(&id);if let Some(b)=b{abort_breath(h,&b)}
}
pub fn reset_breath(){breath_lock().clear();}
pub fn stop_all_breath(h:&mut dyn ServerHost){
 let all:Vec<_>=breath_lock().drain().map(|(_,b)|b).collect();
 for b in all{abort_breath(h,&b);}
}
fn valid_breath_clock(start:i64,end:i64,now:i64)->bool{
 now>=start&&end>start&&now<=end.saturating_add(1)
}
/// Start an actual native item use. If both hands are occupied, borrow
/// the offhand only through a verified atomic swap with a real bag potion.
pub fn start_breath(h:&mut dyn ServerHost,l:LevelRef,e:EntityRef,owner:u128)->bool{
 if breath_active(e.id()){return true}
 if breath_lock().len()>=256||e.level(h)!=Some(l)||e.is_under_water(h)!=Some(true)||
   e.air_supply(h).is_none_or(|n|n>=100)||protected_breath(h,e){return false}
 let (Some(li),Some(uuid),Some(now),Some(_at))=(h.living(e),e.uuid(h),l.game_time(h),e.position(h))else{return false};
 if li.alive(h)!=Some(true)||li.is_sleeping(h)!=Some(false)||li.used_item_hand(h).is_some(){return false}
 let hands=[(Hand::Main,EquipmentSlot::MainHand),(Hand::Off,EquipmentSlot::OffHand)];
 let mut choice=None;let mut free=None;
 for (hand,slot) in hands{
  if let Some(stack)=li.equipment(h,slot){
   if let Some(t)=breath_potion(h,&stack){choice=Some((hand,slot,stack,FoodPlace::Hand(slot),t));break}
  }else if free.is_none(){free=Some((hand,slot));}
 }
 if choice.is_none(){
  let (hand,slot)=free.unwrap_or((Hand::Off,EquipmentSlot::OffHand));
  let occupied=free.is_none();
  let Ok(data)=inv::storage(h,e.id())else{return false};
  for index in inv::bag_indices(inv::local_capacity(h,&data)){
   let Some(stack)=inv::peek(&data,index)else{continue};
   if !borrow_potion_count(stack.count(),occupied){continue}
   if let Some(t)=breath_potion(h,&stack){choice=Some((hand,slot,stack,FoodPlace::Bag(index),t));break}
  }
 }
 let Some((hand,slot,mut stack,origin,effect_ticks))=choice else{return false};
 let mut borrowed=None;
 if let FoodPlace::Bag(index)=origin{
  let before=li.equipment(h,slot);
  if !borrow_potion_count(stack.count(),before.is_some()){return false}
  let mut one=stack.clone();if one.set_count(1).is_err(){return false}
  let mut rest=None;
  if let Some(old)=before.as_ref(){rest=Some(old.clone());borrowed=Some(old.clone());}
  else if stack.count()>1{let mut s=stack.clone();if s.set_count(stack.count()-1).is_err(){return false}rest=Some(s);}
  if !exchange_breath_hand(h,e,slot,index,before.as_ref(),&stack,Some(&one),rest.as_ref()){return false}
  stack=one;
 }
 let mut b=BreathDrink{maid:e,uuid,owner,level:l,hand,slot,stack,origin,borrowed,start:now,end:now,effect_ticks};
 let Some(_normal)=ItemResource::of(&b.stack).use_duration(h).filter(|n|(1..=200).contains(n))else{restore_breath_bag(h,&b);return false};
 if !li.start_using_item(h,hand){restore_breath_bag(h,&b);return false}
 // The use-start hook may change the native duration. Honor it, but reject
 // unbounded or refused uses instead of giving an instant effect.
 let Some(duration)=li.item_use_remaining(h).filter(|n|(1..=200).contains(n))else{
  abort_breath(h,&b);return false
 };
 if li.used_item_hand(h)!=Some(hand)||!exact_breath_hand(h,&b){
  abort_breath(h,&b);return false
 }
 b.end=now.saturating_add(i64::from(duration));
 breath_lock().insert(e.id(),b);
 true
}
pub fn breath_tick(h:&mut dyn ServerHost,l:LevelRef,blocked:&HashSet<u32>){
 let Some(now)=l.game_time(h)else{return};
 let ids:Vec<_>=breath_lock().iter().filter(|(_,b)|b.level==l).map(|(&id,_)|id).collect();
 for id in ids{
  let Some(b)=breath_lock().remove(&id)else{continue};
  if !breath_identity(h,&b){continue}
  let Some(li)=h.living(b.maid)else{continue};
  if li.alive(h)!=Some(true)||crate::owner_id(h,id)!=Some(b.owner)||blocked.contains(&id)||
      crate::waiting(h,id)||inv::standing(h,id)||li.is_sleeping(h)!=Some(false)||
      b.maid.is_under_water(h)!=Some(true)||protected_breath(h,b.maid)||
      !valid_breath_clock(b.start,b.end,now)||!exact_breath_hand(h,&b)||!borrowed_bag_valid(h,&b)||
      li.used_item_hand(h)!=Some(b.hand){
   abort_breath(h,&b);continue
  }
  if now<b.end{
   if let Some(m)=h.mob(b.maid){m.stop(h);let _=m.set_target(h,None);}
   breath_lock().insert(id,b);continue
  }
  let (Some(at),Some(effect),Some(bottle))=(b.maid.position(h),h.effect_key("minecraft:water_breathing"),
      h.item_key(&Identifier::parse_namespaced("minecraft:glass_bottle").unwrap()))else{abort_breath(h,&b);continue};
  stop_breath_pose(h,&b);
  if li.used_item_hand(h).is_some(){abort_breath(h,&b);continue}
  let one=if let Some(old)=b.borrowed.as_ref(){
   let FoodPlace::Bag(index)=b.origin else{abort_breath(h,&b);continue};
   // Atomically consume the physical potion and restore the still-matching
   // weapon. The freed bag slot receives the bottle (or refunded potion if
   // the real effect is refused), never a duplicate of the stored weapon.
   if !exchange_breath_hand(h,b.maid,b.slot,index,Some(&b.stack),old,Some(old),None){abort_breath(h,&b);continue}
   b.stack.clone()
  }else{let Some(one)=take_food(h,b.maid,FoodPlace::Hand(b.slot),&b.stack)else{abort_breath(h,&b);continue};one};
  if !li.add_effect(h,&ActiveEffect::new(effect,b.effect_ticks,0,false,true,true)){
   return_owner_food(h,l,b.maid,at,b.origin,one);continue
  }
  return_owner_food(h,l,b.maid,at,b.origin,ItemStack::of(bottle));
  b.maid.play_sound(h,"minecraft:entity.generic.drink",0.8,1.);
 }
}
#[test]fn breathing_potions_are_exact_and_durations_are_original(){
 let potion=|id:&str|Tag::Compound([("potion".into(),Tag::String(id.into()))].into());
 assert_eq!(breathing_duration(&potion("minecraft:water_breathing")),Some(3600));
 assert_eq!(breathing_duration(&potion("long_water_breathing")),Some(9600));
 for s in ["minecraft:water","minecraft:strong_water_breathing","other:water_breathing","minecraft:healing"]{assert_eq!(breathing_duration(&potion(s)),None);}
 let custom=Tag::Compound([("potion".into(),Tag::String("minecraft:water_breathing".into())),("custom_effects".into(),Tag::List(vec![Tag::Compound(Default::default())]))].into());
 assert_eq!(breathing_duration(&custom),None);
 assert!(valid_breath_clock(100,132,100));assert!(valid_breath_clock(100,132,132));
 assert!(!valid_breath_clock(100,132,99));assert!(!valid_breath_clock(100,132,134));assert!(!valid_breath_clock(100,100,100));
}

#[test]fn occupied_offhand_requires_single_potion_not_partial_exchange(){
 assert!(borrow_potion_count(1,true));assert!(!borrow_potion_count(2,true));
 assert!(borrow_potion_count(4,false));assert!(!borrow_potion_count(0,false));assert!(!borrow_potion_count(0,true));
}


// Original MaidHealSelfTask, MaidCheckRateTask, DefaultMaidHealSelfMeal
// at 8a3ac5e9. NCLR's native mob use pose does not time out or consume,
// so the explicit validated clock commits one real food and its effects.
#[derive(Clone,Copy,PartialEq,Eq)]
enum MealKind{Heal,Work,Home}
struct HomeMeal{cell:[i32;3],seat:u128,borrow:Option<super::physical_picnic::BorrowedHand>}
struct HealMeal{
 kind:MealKind,maid:EntityRef,uuid:u128,owner:u128,level:LevelRef,hand:Hand,slot:EquipmentSlot,
 stack:ItemStack,origin:FoodPlace,borrowed:Option<ItemStack>,start:i64,end:i64,
 total:f32,plan:ConsumePlan,remainder:Option<ItemStack>,sound:String,home:Option<HomeMeal>,
}
static HEAL_MEALS:LazyLock<Mutex<HashMap<u32,HealMeal>>>=LazyLock::new(||Mutex::new(HashMap::new()));
static HEAL_NEXT:LazyLock<Mutex<HashMap<u32,(u128,i64)>>>=LazyLock::new(||Mutex::new(HashMap::new()));
static HOME_NEXT:LazyLock<Mutex<HashMap<u32,(u128,i64)>>>=LazyLock::new(||Mutex::new(HashMap::new()));
static WORK_NEXT:LazyLock<Mutex<HashMap<u32,(u128,i64)>>>=LazyLock::new(||Mutex::new(HashMap::new()));
fn meals()->std::sync::MutexGuard<'static,HashMap<u32,HealMeal>>{HEAL_MEALS.lock().unwrap_or_else(|e|e.into_inner())}
pub fn heal_meal_active(id:u32)->bool{meals().contains_key(&id)}
pub fn heal_meal_any()->bool{!meals().is_empty()}
pub fn home_meal_active(id:u32)->bool{meals().get(&id).is_some_and(|b|b.kind==MealKind::Home)}
pub fn cancel_home_meal(h:&mut dyn ServerHost,id:u32){
 let b={let mut m=meals();if m.get(&id).is_some_and(|b|b.kind==MealKind::Home){m.remove(&id)}else{None}};
 if let Some(b)=b{meal_abort(h,&b);}
}
fn home_meal_point(total:f32,roll:i32)->Option<i32>{
 if !total.is_finite()||total<=0.||total>128.||!(0..15).contains(&roll){return None}
 let point=total.round() as i32/15;
 let tail=total-point as f32*15.;
 Some(point+i32::from(tail>0.&&(roll as f32)<tail))
}
fn home_meal_seat(h:&dyn Host,b:&HealMeal)->bool{
 b.home.as_ref().is_some_and(|m|super::maid_joy::picnic_source(h,b.level,b.maid)==Some((m.cell,m.seat)))
}
fn home_meal_allowed(h:&mut dyn ServerHost,b:&HealMeal)->bool{
 super::maid_schedule::current(h,b.level,b.maid.id())==super::maid_schedule::Phase::Leisure
 &&inv::home_meal_ready(h,b.maid)&&home_meal_seat(h,b)
}
fn work_meal_point(total:f32,roll:i32)->Option<i32>{
 (total.is_finite()&&total>0.&&total<=128.&&(0..100).contains(&roll)).then(||i32::from((roll as f32)>=total))
}
fn work_meal_allowed(h:&mut dyn ServerHost,l:LevelRef,e:EntityRef)->bool{
 crate::maid_schedule::current(h,l,e.id())==crate::maid_schedule::Phase::Work
  && !matches!(inv::work_mode(h,e.id()),1|2) && inv::work_meal_ready(h,e)
}

pub fn heal_meal_needed(hp:f32,max:f32)->bool{hp.is_finite()&&max.is_finite()&&hp>0.&&max-hp>=2.}
fn heal_blacklisted(name:&str)->bool{matches!(name,"minecraft:pufferfish"|"minecraft:poisonous_potato"|"minecraft:rotten_flesh"|"minecraft:spider_eye")}
fn heal_amount(total:f32,roll:i32)->f32{if total.is_finite()&&total>0.&&total<=128.&&(0..5).contains(&roll)&&(roll as f32)<total{(total/5.).max(1.)}else{0.}}
fn meal_blacklisted(kind:MealKind,name:&str)->bool{heal_blacklisted(name)||(matches!(kind,MealKind::Work|MealKind::Home)&&name=="minecraft:chorus_fruit")}
fn meal_food(h:&dyn Host,kind:MealKind,place:FoodPlace,stack:ItemStack)->Option<OwnerFood>{
 let name=stack.item().id(h);
 if meal_blacklisted(kind,&name){return None}
 let f=owner_food(h,place,stack,OwnerNeeds{hunger:20,dying:true,..OwnerNeeds::default()})?;
 let total=f.nutrition as f32*(1.+2.*f.saturation);
 (f.nutrition>0&&total.is_finite()&&total>0.&&total<=128.&&ItemResource::of(&f.stack).use_duration(h).is_some_and(|n|(1..=200).contains(&n))).then_some(f)
}
fn meal_identity(h:&mut dyn ServerHost,b:&HealMeal)->bool{
 h.entity(b.maid.id())==Some(b.maid)&&b.maid.uuid(h)==Some(b.uuid)&&b.maid.level(h)==Some(b.level)
}
fn meal_hand(h:&dyn ServerHost,b:&HealMeal)->bool{h.living(b.maid).and_then(|l|l.equipment(h,b.slot)).as_ref()==Some(&b.stack)}
fn meal_bag(h:&mut dyn ServerHost,b:&HealMeal)->bool{
 if let Some(m)=&b.home{return m.borrow.as_ref().is_none_or(|b0|b0.valid(h,b.maid));}
 let FoodPlace::Bag(index)=b.origin else{return true};
 inv::storage(h,b.maid.id()).is_ok_and(|d|inv::bag_indices(inv::local_capacity(h,&d)).any(|i|i==index)&&inv::peek(&d,index).as_ref()==b.borrowed.as_ref())
}
fn meal_exchange(h:&mut dyn ServerHost,e:EntityRef,slot:EquipmentSlot,index:usize,before_hand:Option<&ItemStack>,before_bag:Option<&ItemStack>,after_hand:Option<&ItemStack>,after_bag:Option<&ItemStack>)->bool{
 let Some(living)=h.living(e)else{return false};
 let place=ItemPlace::Strict(Box::new(ItemPlace::Equipment{entity:e.id(),slot}));
 h.transaction(|h,tx|{
  let mut d=inv::storage(h,e.id()).map_err(|_|())?;
  if !inv::bag_indices(inv::local_capacity(h,&d)).any(|i|i==index)||inv::peek(&d,index).as_ref()!=before_bag||
      living.equipment(h,slot).as_ref()!=before_hand||place.stack(h).as_ref()!=before_hand{return Err(())}
  if let Some(old)=before_hand{
   if place.extract(h,tx,&ItemResource::of(old),old.count())!=old.count()||place.stack(h).is_some(){return Err(())}
  }
  if let Some(new)=after_hand{if place.insert(h,tx,&ItemResource::of(new),new.count())!=new.count(){return Err(())}}
  if place.stack(h).as_ref()!=after_hand||living.equipment(h,slot).as_ref()!=after_hand{return Err(())}
  if d.len()<=index{d.resize(index+1,None);}
  d[index]=after_bag.map(|v|(ItemResource::of(v),v.count()));
  inv::BAG.set(h,Holder::Entity(e.id()),d).map_err(|_|())?;
  Ok::<(),()>(())
 }).is_ok()
}
fn meal_stop_pose(h:&mut dyn ServerHost,b:&HealMeal){
 if b.kind==MealKind::Home&&meal_identity(h,b){super::rig::home_food_pose(h,b.maid,0);}
 if meal_identity(h,b)&&meal_hand(h,b){if let Some(l)=h.living(b.maid){if l.used_item_hand(h)==Some(b.hand){let _=l.release_using_item(h);}}}
}
fn meal_abort(h:&mut dyn ServerHost,b:&HealMeal){
 meal_stop_pose(h,b);
 if !meal_identity(h,b)||!meal_hand(h,b)||!meal_bag(h,b)||h.living(b.maid).and_then(|l|l.alive(h))!=Some(true){return}
 if let Some(m)=&b.home{
  if home_meal_seat(h,b){let _=super::physical_picnic::return_meal(h,b.level,m.cell,b.maid,b.slot,&b.stack,m.borrow.as_ref());}
  return
 }
 if let FoodPlace::Bag(index)=b.origin{let _=meal_exchange(h,b.maid,b.slot,index,Some(&b.stack),b.borrowed.as_ref(),b.borrowed.as_ref(),Some(&b.stack));}
}
pub fn cancel_heal_meal(h:&mut dyn ServerHost,id:u32){let b=meals().remove(&id);if let Some(b)=b{meal_abort(h,&b);}}
pub fn forget_heal_meal(h:&mut dyn ServerHost,id:u32){cancel_heal_meal(h,id);HEAL_NEXT.lock().unwrap_or_else(|e|e.into_inner()).remove(&id);WORK_NEXT.lock().unwrap_or_else(|e|e.into_inner()).remove(&id);HOME_NEXT.lock().unwrap_or_else(|e|e.into_inner()).remove(&id);}
pub fn reset_heal_meals(){meals().clear();HEAL_NEXT.lock().unwrap_or_else(|e|e.into_inner()).clear();WORK_NEXT.lock().unwrap_or_else(|e|e.into_inner()).clear();HOME_NEXT.lock().unwrap_or_else(|e|e.into_inner()).clear();}
pub fn stop_all_heal_meals(h:&mut dyn ServerHost){let all:Vec<_>=meals().drain().map(|(_,b)|b).collect();for b in all{meal_abort(h,&b);}}
fn self_meal_delay(r:i32)->i64{50+i64::from(r.clamp(0,49))}
pub fn start_heal_meal(h:&mut dyn ServerHost,l:LevelRef,e:EntityRef,owner:u128)->bool{
 start_meal(h,l,e,owner,MealKind::Heal)
}
pub fn start_work_meal(h:&mut dyn ServerHost,l:LevelRef,e:EntityRef,owner:u128)->bool{
 start_meal(h,l,e,owner,MealKind::Work)
}
pub fn start_home_meal(h:&mut dyn ServerHost,l:LevelRef,e:EntityRef,owner:u128)->bool{
 if home_meal_active(e.id()){return true}
 if heal_meal_active(e.id())||meals().len()>=256||breath_active(e.id())||e.is_under_water(h)!=Some(false)||!inv::home_meal_ready(h,e){return false}
 if super::maid_schedule::current(h,l,e.id())!=super::maid_schedule::Phase::Leisure{return false}
 let (Some(li),Some(uuid),Some(now),Some((cell,seat)))=(h.living(e),e.uuid(h),l.game_time(h),super::maid_joy::picnic_source(h,l,e))else{return false};
 if li.alive(h)!=Some(true)||li.is_sleeping(h)!=Some(false)||li.used_item_hand(h).is_some(){return false}
 {let mut next=HOME_NEXT.lock().unwrap_or_else(|e|e.into_inner());
  if next.get(&e.id()).is_some_and(|(u,n)|*u==uuid&&now<*n&&*n-now<=50){return false}
  if next.len()>=512&&!next.contains_key(&e.id()){return false}
  next.insert(e.id(),(uuid,now.saturating_add(50)));
 }
 let (hand,slot)=if li.equipment(h,EquipmentSlot::MainHand).is_none(){(Hand::Main,EquipmentSlot::MainHand)}else{(Hand::Off,EquipmentSlot::OffHand)};
 let mut candidates=super::physical_picnic::meal_candidates(h,l,cell).into_iter()
  .filter_map(|(i,s)|meal_food(h,MealKind::Home,FoodPlace::Hand(slot),s).map(|f|(i,f))).collect::<Vec<_>>();
 if candidates.is_empty(){return false}
 let index=l.with_random(h,|r|r.next_int_bound(candidates.len()as i32).unwrap_or(-1)).unwrap_or(-1);
 if index<0||index as usize>=candidates.len(){return false}
 let (index,f)=candidates.swap_remove(index as usize);
 let Some((one,borrow))=super::physical_picnic::take_for_meal(h,l,cell,e,slot,index,&f.stack)else{return false};
 let total=f.nutrition as f32*(1.+2.*f.saturation);
 let mut b=HealMeal{kind:MealKind::Home,maid:e,uuid,owner,level:l,hand,slot,stack:one,origin:FoodPlace::Hand(slot),borrowed:None,start:now,end:now,total,plan:f.plan,remainder:f.remainder,sound:f.sound,home:Some(HomeMeal{cell,seat,borrow})};
 if !li.start_using_item(h,hand){meal_abort(h,&b);return false}
 let Some(duration)=li.item_use_remaining(h).filter(|n|(1..=200).contains(n))else{meal_abort(h,&b);return false};
 if li.used_item_hand(h)!=Some(hand)||!meal_hand(h,&b)||!meal_bag(h,&b){meal_abort(h,&b);return false}
 let drink=ItemResource::of(&b.stack).value(h,&ComponentId::new("minecraft:consumable").unwrap()).is_some_and(|v|match v{
  Tag::Compound(c)=>tag_text(c.get(&"animation".into())).is_some_and(|a|a=="drink"||a=="minecraft:drink"),_=>false});
 let mode=match (hand,drink){(Hand::Main,false)=>1,(Hand::Off,false)=>2,(Hand::Main,true)=>3,(Hand::Off,true)=>4};
 super::rig::home_food_pose(h,e,mode);
 b.end=now.saturating_add(i64::from(duration));meals().insert(e.id(),b);true
}
fn start_meal(h:&mut dyn ServerHost,l:LevelRef,e:EntityRef,owner:u128,kind:MealKind)->bool{
 if heal_meal_active(e.id()){return true}
 if meals().len()>=256||e.level(h)!=Some(l)||breath_active(e.id())||e.is_under_water(h)!=Some(false){return false}
 let (Some(li),Some(uuid),Some(now))=(h.living(e),e.uuid(h),l.game_time(h))else{return false};
 if li.alive(h)!=Some(true)||li.is_sleeping(h)!=Some(false)||li.used_item_hand(h).is_some(){return false}
 let injured=li.health(h).zip(li.max_health(h)).is_some_and(|(hp,max)|heal_meal_needed(hp,max));
 if (kind==MealKind::Heal&&!injured)||(kind==MealKind::Work&&(injured||!work_meal_allowed(h,l,e))){return false}
 let next_map=if kind==MealKind::Heal{&HEAL_NEXT}else{&WORK_NEXT};
 {let next=next_map.lock().unwrap_or_else(|e|e.into_inner());if next.get(&e.id()).is_some_and(|(u,n)|*u==uuid&&now<*n&&*n-now<=100){return false}}
 let delay=l.with_random(h,|r|self_meal_delay(r.next_int_bound(50).unwrap_or(0))).unwrap_or(50);
 {let mut next=next_map.lock().unwrap_or_else(|e|e.into_inner());if next.len()>=512&&!next.contains_key(&e.id()){return false}next.insert(e.id(),(uuid,now.saturating_add(delay)));}
 let hands=[(Hand::Main,EquipmentSlot::MainHand),(Hand::Off,EquipmentSlot::OffHand)];
 let mut choice=None;let mut free=None;
 for (hand,slot) in hands{
  if let Some(stack)=li.equipment(h,slot){if let Some(food)=meal_food(h,kind,FoodPlace::Hand(slot),stack){choice=Some((hand,slot,food));break}}
  else if free.is_none(){free=Some((hand,slot));}
 }
 if choice.is_none(){
  let (hand,slot)=free.unwrap_or((Hand::Off,EquipmentSlot::OffHand));
  let Ok(data)=inv::storage(h,e.id())else{return false};
  for index in inv::bag_indices(inv::local_capacity(h,&data)){
   let Some(stack)=inv::peek(&data,index)else{continue};
   if let Some(food)=meal_food(h,kind,FoodPlace::Bag(index),stack){choice=Some((hand,slot,food));break}
  }
 }
 let Some((hand,slot,f))=choice else{return false};
 let mut borrowed=None;
 if let FoodPlace::Bag(index)=f.place{
  borrowed=li.equipment(h,slot);
  if !meal_exchange(h,e,slot,index,borrowed.as_ref(),Some(&f.stack),Some(&f.stack),borrowed.as_ref()){return false}
 }
 let total=f.nutrition as f32*(1.+2.*f.saturation);
 let mut b=HealMeal{kind,maid:e,uuid,owner,level:l,hand,slot,stack:f.stack,origin:f.place,borrowed,start:now,end:now,total,plan:f.plan,remainder:f.remainder,sound:f.sound,home:None};
 if !li.start_using_item(h,hand){meal_abort(h,&b);return false}
 let Some(duration)=li.item_use_remaining(h).filter(|n|(1..=200).contains(n))else{meal_abort(h,&b);return false};
 if li.used_item_hand(h)!=Some(hand)||!meal_hand(h,&b)||!meal_bag(h,&b){meal_abort(h,&b);return false}
 b.end=now.saturating_add(i64::from(duration));meals().insert(e.id(),b);true
}
pub fn heal_meal_tick(h:&mut dyn ServerHost,l:LevelRef,blocked:&HashSet<u32>,particle:Option<ParticleKey>,heart:Option<ParticleKey>){
 let Some(now)=l.game_time(h)else{return};
 let ids:Vec<_>=meals().iter().filter(|(_,b)|b.level==l).map(|(&id,_)|id).collect();
 for id in ids{
  let Some(b)=meals().remove(&id)else{continue};
  if !meal_identity(h,&b){continue}
  let Some(li)=h.living(b.maid)else{continue};
  if li.alive(h)!=Some(true)||crate::owner_id(h,id)!=Some(b.owner)||blocked.contains(&id)||
    crate::waiting(h,id)||inv::standing(h,id)||li.is_sleeping(h)!=Some(false)||b.maid.is_under_water(h)!=Some(false)||
    (b.kind==MealKind::Work&&(!work_meal_allowed(h,l,b.maid)||li.health(h).zip(li.max_health(h)).is_some_and(|(hp,max)|heal_meal_needed(hp,max))))||
    (b.kind==MealKind::Home&&!home_meal_allowed(h,&b))||
    !valid_breath_clock(b.start,b.end,now)||!meal_hand(h,&b)||!meal_bag(h,&b)||li.used_item_hand(h)!=Some(b.hand){meal_abort(h,&b);continue}
  if now<b.end{
   if let Some(m)=h.mob(b.maid){m.stop(h);let _=m.set_target(h,None);}
   meals().insert(id,b);continue
  }
  let Some(at)=b.maid.position(h)else{meal_abort(h,&b);continue};
  if let Some(m)=&b.home{if !super::physical_picnic::intact(h,l,m.cell){meal_abort(h,&b);continue}}
  meal_stop_pose(h,&b);
  if li.used_item_hand(h).is_some(){meal_abort(h,&b);continue}
  let mut remainder=b.remainder.clone();
  let one=if let Some(m)=&b.home{
    if !super::physical_picnic::finish_meal_hand(h,b.maid,b.slot,&b.stack,m.borrow.as_ref()){
     meal_abort(h,&b);continue
    }
    b.stack.clone()
  }else{match b.origin{
   FoodPlace::Bag(index)=>{
    let mut one=b.stack.clone();if one.set_count(1).is_err(){meal_abort(h,&b);continue}
    let left=if b.stack.count()>1{let mut s=b.stack.clone();if s.set_count(b.stack.count()-1).is_err(){meal_abort(h,&b);continue}Some(s)}else{remainder.take()};
    if !meal_exchange(h,b.maid,b.slot,index,Some(&b.stack),b.borrowed.as_ref(),b.borrowed.as_ref(),left.as_ref()){
     meal_abort(h,&b);continue
    }one
   }
   FoodPlace::Hand(slot)=>{let Some(one)=take_food(h,b.maid,FoodPlace::Hand(slot),&b.stack)else{meal_abort(h,&b);continue};one}
  }};
  // Heal after committed one-food consumption, unlike a speculative
  // start-time heal that can be exploited by interrupting/repeating use.
  if b.kind==MealKind::Heal{
   let amount=l.with_random(h,|r|heal_amount(b.total,r.next_int_bound(5).unwrap_or(4))).unwrap_or(0.);
   let prior=li.health(h).unwrap_or(0.);
   if amount>0.&&li.heal(h,amount)&&li.health(h).is_some_and(|v|v>prior){
    if let Some(key)=particle{let mut p=ParticleOptions::simple(key);p.color=[0.9,0.1,0.1,1.0];let _=l.send_particles(h,&p,None,[at[0],at[1]+0.9,at[2]],[0.35,0.5,0.35],0.02,8);}
   }
  }else if b.kind==MealKind::Home{
   let point=l.with_random(h,|r|home_meal_point(b.total,r.next_int_bound(15).unwrap_or(-1))).flatten().unwrap_or(0);
   if inv::finish_home_meal(h,b.maid,point){if let Some(k)=heart{let _=l.send_particles(h,&ParticleOptions::simple(k),None,[at[0],at[1]+1.2,at[2]],[0.25,0.2,0.25],0.,3);}}
  }else{
   // Keep the source's deliberately inverted roll: roll < total yields 0.
   // Commit the cooldown even if the roll awards zero.
   let point=l.with_random(h,|r|work_meal_point(b.total,r.next_int_bound(100).unwrap_or(-1))).flatten().unwrap_or(0);
   if inv::finish_work_meal(h,b.maid,point){if let Some(k)=heart{let _=l.send_particles(h,&ParticleOptions::simple(k),None,[at[0],at[1]+1.2,at[2]],[0.25,0.2,0.25],0.,1);}}
  }
  for i in 0..b.plan.count{let _=li.apply_consume_effect(h,&one,i);}
  if let Some(r)=remainder{return_owner_food(h,l,b.maid,at,b.origin,r);}
  let _=b.maid.play_sound(h,&b.sound,0.8,1.);
  {let map=match b.kind{MealKind::Heal=>&HEAL_NEXT,MealKind::Work=>&WORK_NEXT,MealKind::Home=>&HOME_NEXT};let mut next=map.lock().unwrap_or_else(|e|e.into_inner());if let Some((u,t))=next.get_mut(&id){if *u==b.uuid{*t=(*t).max(now.saturating_add(40));}}}
 }
}
#[test]fn original_work_meal_probability_boundaries(){
 assert_eq!(work_meal_point(20.,19),Some(0));assert_eq!(work_meal_point(20.,20),Some(1));
 assert_eq!(work_meal_point(34.2,34),Some(0));assert_eq!(work_meal_point(34.2,35),Some(1));
 assert_eq!(work_meal_point(110.,99),Some(0));assert_eq!(work_meal_point(f32::NAN,0),None);
 assert_eq!(work_meal_point(5.,100),None);assert_eq!(work_meal_point(0.,1),None);
 assert!(meal_blacklisted(MealKind::Work,"minecraft:chorus_fruit"));assert!(!meal_blacklisted(MealKind::Heal,"minecraft:chorus_fruit"));
 for name in ["minecraft:pufferfish","minecraft:poisonous_potato","minecraft:rotten_flesh","minecraft:spider_eye"]{assert!(meal_blacklisted(MealKind::Work,name));}
 assert!(!meal_blacklisted(MealKind::Work,"minecraft:bread"));
}
#[test]fn original_self_meal_health_chance_and_cooldown(){
 assert!(!heal_meal_needed(19.,20.));assert!(heal_meal_needed(18.,20.));assert!(!heal_meal_needed(0.,20.));
 assert_eq!(self_meal_delay(0),50);assert_eq!(self_meal_delay(49),99);
 assert_eq!(heal_amount(1.5,1),1.);assert_eq!(heal_amount(1.5,2),0.);assert_eq!(heal_amount(20.,4),4.);
 assert_eq!(heal_amount(f32::NAN,0),0.);assert_eq!(heal_amount(0.,0),0.);
 for k in ["minecraft:pufferfish","minecraft:poisonous_potato","minecraft:rotten_flesh","minecraft:spider_eye"]{assert!(heal_blacklisted(k));}
 assert!(!heal_blacklisted("minecraft:cooked_beef"));
}

#[test]fn original_home_meal_probability_and_blacklist(){
 assert_eq!(home_meal_point(20.,4),Some(2));assert_eq!(home_meal_point(20.,5),Some(1));
 assert_eq!(home_meal_point(34.2,4),Some(3));assert_eq!(home_meal_point(34.2,5),Some(2));
 assert_eq!(home_meal_point(14.8,14),Some(1));assert_eq!(home_meal_point(4.,4),Some(0));
 assert_eq!(home_meal_point(f32::NAN,0),None);assert_eq!(home_meal_point(4.,15),None);
 for name in ["minecraft:pufferfish","minecraft:poisonous_potato","minecraft:rotten_flesh","minecraft:spider_eye","minecraft:chorus_fruit"]{assert!(meal_blacklisted(MealKind::Home,name));}
 assert!(!meal_blacklisted(MealKind::Home,"minecraft:cooked_beef"));
}
