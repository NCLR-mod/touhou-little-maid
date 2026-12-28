//! 烹饪工作模式（mode 24）：先把背包里的生食送进熔炉背包烤熟、顺手收成品，
//! 没有可烤的东西时按原版食物配方现场合成。
//! 原版没有"烹饪"任务，这是本模组新增的工作模式（详见 README）。
use mod_api::*;
use super::maid_inventory::{self,peek};
use super::maid_oven;

/// 原版食物配方：材料 → 成品。`back` 是合成后返还的容器（蛋糕返还 3 个空桶）。
struct Food { inputs:&'static [(&'static str,u32)], out:&'static str, count:u32, back:&'static [(&'static str,u32)] }

const FOODS:&[Food]=&[
 Food{inputs:&[("minecraft:wheat",3)],out:"minecraft:bread",count:1,back:&[]},
 Food{inputs:&[("minecraft:wheat",2),("minecraft:cocoa_beans",1)],out:"minecraft:cookie",count:8,back:&[]},
 Food{inputs:&[("minecraft:pumpkin",1),("minecraft:sugar",1),("minecraft:egg",1)],out:"minecraft:pumpkin_pie",count:1,back:&[]},
 Food{inputs:&[("minecraft:red_mushroom",1),("minecraft:brown_mushroom",1),("minecraft:bowl",1)],out:"minecraft:mushroom_stew",count:1,back:&[]},
 Food{inputs:&[("minecraft:beetroot",6),("minecraft:bowl",1)],out:"minecraft:beetroot_soup",count:1,back:&[]},
 Food{inputs:&[("minecraft:milk_bucket",3),("minecraft:sugar",2),("minecraft:egg",1),("minecraft:wheat",3)],out:"minecraft:cake",count:1,back:&[("minecraft:bucket",3)]},
 Food{inputs:&[("minecraft:gold_nugget",8),("minecraft:carrot",1)],out:"minecraft:golden_carrot",count:1,back:&[]},
 Food{inputs:&[("minecraft:gold_ingot",8),("minecraft:apple",1)],out:"minecraft:golden_apple",count:1,back:&[]},
 Food{inputs:&[("minecraft:cooked_rabbit",1),("minecraft:baked_potato",1),("minecraft:carrot",1),("minecraft:brown_mushroom",1),("minecraft:bowl",1)],out:"minecraft:rabbit_stew",count:1,back:&[]},
];

/// 熔炉能烤的生食 → 熟食（原版 smelting 的主食部分）。
const BAKE:&[(&str,&str)]=&[
 ("minecraft:beef","minecraft:cooked_beef"),("minecraft:porkchop","minecraft:cooked_porkchop"),
 ("minecraft:chicken","minecraft:cooked_chicken"),("minecraft:mutton","minecraft:cooked_mutton"),
 ("minecraft:rabbit","minecraft:cooked_rabbit"),("minecraft:cod","minecraft:cooked_cod"),
 ("minecraft:salmon","minecraft:cooked_salmon"),("minecraft:potato","minecraft:baked_potato"),
 ("minecraft:kelp","minecraft:dried_kelp"),
];

const FUELS:&[&str]=&[
 "minecraft:coal","minecraft:charcoal","minecraft:coal_block","minecraft:oak_planks",
 "minecraft:oak_log","minecraft:stick","minecraft:blaze_rod",
];

fn codec_encode(v:&i32)->Result<Compound,AttachmentError>{
 let c:Compound=[("v".into(),Tag::Int(*v))].into();
 Ok(c)
}
fn codec_decode(c:&Compound)->Result<i32,AttachmentError>{
 match c.values().next(){Some(Tag::Int(v))=>Ok(*v),Some(Tag::Byte(v))=>Ok(*v as i32),Some(Tag::Short(v))=>Ok(*v as i32),_=>Err(AttachmentError::Decode)}
}
/// 没有熔炉背包时的"自己生火"进度（200 tick 烤熟一个）。
static COOK_PROGRESS:AttachmentType<i32>=AttachmentType{
 namespace:"touhou_little_maid",name:"cook_progress",default:||0,copy_on_death:false,
 codec:Some(AttachmentCodec{encode:codec_encode,decode:codec_decode}),sync:false,
};

fn cap_of(host:&dyn Host,data:&StackList<ItemResource>)->usize {
 maid_inventory::local_capacity(host,data)
}

fn count_of(host:&dyn Host,data:&StackList<ItemResource>,name:&str)->u32 {
 let cap=cap_of(host,data);
 maid_inventory::bag_indices(cap).filter_map(|i|peek(data,i)).filter(|s|s.item().id(host)==name).map(|s|s.count()).sum()
}

fn has(host:&mut dyn ServerHost,id:u32,name:&str,n:u32)->bool {
 maid_inventory::storage(host,id).ok().is_some_and(|d|count_of(host,&d,name)>=n)
}

/// 原子地扣掉 n 个同名物品；不够就一个都不扣。
fn take_n(host:&mut dyn ServerHost,id:u32,name:&str,n:u32)->bool {
 let Ok(mut data)=maid_inventory::storage(host,id) else {return false};
 let cap=cap_of(host,&data);
 if count_of(host,&data,name)<n {return false}
 let mut left=n;
 for i in maid_inventory::bag_indices(cap) {
  if left==0 {break}
  let Some(s)=peek(&data,i) else {continue};
  if s.item().id(host)!=name {continue}
  let Some((r,have))=data[i].clone() else {continue};
  let take=left.min(have);
  data[i]=if have>take {Some((r,have-take))} else {None};
  left-=take;
 }
 if left>0 {return false}
 maid_inventory::BAG.set(host,Holder::Entity(id),data).is_ok()
}

fn push(host:&mut dyn ServerHost,level:LevelRef,maid:EntityRef,stack:ItemStack){
 if let Some(left)=maid_inventory::store_loot(host,maid,stack) {
  if let Some(p)=maid.position(host) {let _=level.spawn_item(host,p[0],p[1]+0.6,p[2],left,10);}
 }
}

fn make(host:&dyn Host,name:&str,n:u32)->Option<ItemStack>{
 let key=host.item_key(&Identifier::parse_namespaced(name)?)?;
 let mut stack=ItemStack::of(key);
 stack.set_count(n).ok()?;
 Some(stack)
}

/// 熔炉背包的在烤逻辑：收成品、补生食、补燃料。返回 true 表示有活正在干。
fn bake(host:&mut dyn ServerHost,level:LevelRef,maid:EntityRef,id:u32)->bool {
 let Ok(mut data)=maid_inventory::storage(host,id) else {return false};
 if let Some(out)=peek(&data,maid_oven::OUT) {
  if data.len()<=maid_oven::OUT {data.resize(maid_oven::OUT+1,None);}
  data[maid_oven::OUT]=None;
  let _=maid_inventory::BAG.set(host,Holder::Entity(id),data);
  push(host,level,maid,out);
  data=maid_inventory::storage(host,id).unwrap_or_default();
 }
 let mut cooking=peek(&data,maid_oven::INPUT).is_some();
 if !cooking {
  let cap=cap_of(host,&data);
  let mut raw=None;
  for i in maid_inventory::bag_indices(cap) {
   let Some(s)=peek(&data,i) else {continue};
   let name=s.item().id(host);
   if BAKE.iter().any(|(from,_)|*from==name) {raw=Some(name);break}
  }
  if let Some(name)=raw {
   if let Some(one)=maid_inventory::pack_take_one(host,id,&name) {
    data=maid_inventory::storage(host,id).unwrap_or_default();
    if data.len()<=maid_oven::INPUT {data.resize(maid_oven::INPUT+1,None);}
    data[maid_oven::INPUT]=Some((ItemResource::of(&one),1));
    let _=maid_inventory::BAG.set(host,Holder::Entity(id),data.clone());
    cooking=true;
   }
  }
 }
 if peek(&data,maid_oven::FUEL).is_none() {
  let fuel=FUELS.iter().copied().find(|n|has(host,id,n,1));
  if let Some(name)=fuel {
   if let Some(one)=maid_inventory::pack_take_one(host,id,name) {
    data=maid_inventory::storage(host,id).unwrap_or_default();
    if data.len()<=maid_oven::FUEL {data.resize(maid_oven::FUEL+1,None);}
    data[maid_oven::FUEL]=Some((ItemResource::of(&one),1));
    let _=maid_inventory::BAG.set(host,Holder::Entity(id),data);
   }
  }
 }
 cooking
}

/// 现场合成：按 FOODS 的顺序做第一道凑得齐的菜，一次一份。
fn cook(host:&mut dyn ServerHost,level:LevelRef,maid:EntityRef,id:u32)->bool {
 for food in FOODS {
  if !food.inputs.iter().all(|(name,n)|has(host,id,name,*n)) {continue}
  for (name,n) in food.inputs {
   if !take_n(host,id,name,*n) {return false}
  }
  if let Some(stack)=make(host,food.out,food.count) {push(host,level,maid,stack);}
  for (name,n) in food.back {
   if let Some(stack)=make(host,name,*n) {push(host,level,maid,stack);}
  }
  return true
 }
 false
}

/// 没有熔炉背包时，酒狐自己生火烤：一个 200 tick，不额外耗燃料（简化，README 有记）。
fn bake_in_pack(host:&mut dyn ServerHost,level:LevelRef,maid:EntityRef,id:u32,dt:i32)->bool{
 let Ok(data)=maid_inventory::storage(host,id) else {return false};
 let cap=cap_of(host,&data);
 let found=maid_inventory::bag_indices(cap).filter_map(|i|peek(&data,i)).map(|s|s.item().id(host))
  .find(|n|BAKE.iter().any(|(from,_)|from==n));
 let Some(raw)=found else {return false};
 let p=COOK_PROGRESS.get_existing(host,Holder::Entity(id)).ok().flatten().unwrap_or(0)+dt.max(1);
 if p<200 {let _=COOK_PROGRESS.set(host,Holder::Entity(id),p);return true}
 let _=COOK_PROGRESS.set(host,Holder::Entity(id),0);
 if !take_n(host,id,&raw,1) {return false}
 let out=BAKE.iter().find(|(from,_)|*from==raw).map(|(_,to)|*to).unwrap_or("");
 if let Some(stack)=make(host,out,1) {push(host,level,maid,stack);}
 maid.play_sound(host,"minecraft:block.furnace.fire_crackle",0.5,1.2);
 true
}

/// 每 10 tick 调用一次（dt=10）。
pub fn tick(host:&mut dyn ServerHost,level:LevelRef,id:u32,dt:i32){
 let Ok(data)=maid_inventory::storage(host,id) else {return};
 let Some(pack)=peek(&data,maid_inventory::PACK_INDEX) else {return};
 let Some(maid)=host.entity(id) else {return};
 let oven=pack.item().id(host).ends_with(":furnace_backpack");
 // 有熔炉背包走原版熔炉（耗燃料），没有就自己生火慢慢烤。
 let cooking=if oven {bake(host,level,maid,id)}else{bake_in_pack(host,level,maid,id,dt)};
 // 烤着东西时不再合成，免得把要烤的生食当材料吃掉。合成每 4 秒一次。
 if !cooking && level.game_time(host).is_some_and(|t|t%40==0) {
  if cook(host,level,maid,id) && level.game_time(host).is_some_and(|t|t%120==0) {
   maid.play_sound(host,"minecraft:block.furnace.fire_crackle",0.5,1.2);
  }
 }
}
