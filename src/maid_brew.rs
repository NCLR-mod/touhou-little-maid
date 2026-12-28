//! 酿造工作模式（mode 25）：背包里取一瓶药水当底，配上原版酿造材料，400 tick 出一瓶新药水。
//! 没有现成水瓶时，用背包里的玻璃瓶就近装水（3 格内的水源）。
//! 原版没有"酿造"任务，这是本模组新增的工作模式（详见 README）。
use mod_api::*;
use super::maid_inventory::{self,peek};

pub const INPUT:usize=220;
pub const MAT:usize=221;
pub const OUT:usize=222;
const TIME:i32=400;

/// (底药水, 材料, 产物)：原版酿造台的基础链、强化（荧石粉）、延长（红石）、腐化（发酵蛛眼）。
const BREW:&[(&str,&str,&str)]=&[
 ("minecraft:water","minecraft:nether_wart","minecraft:awkward"),
 ("minecraft:awkward","minecraft:sugar","minecraft:swiftness"),
 ("minecraft:awkward","minecraft:rabbit_foot","minecraft:leaping"),
 ("minecraft:awkward","minecraft:glistering_melon_slice","minecraft:healing"),
 ("minecraft:awkward","minecraft:spider_eye","minecraft:poison"),
 ("minecraft:awkward","minecraft:ghast_tear","minecraft:regeneration"),
 ("minecraft:awkward","minecraft:magma_cream","minecraft:fire_resistance"),
 ("minecraft:awkward","minecraft:pufferfish","minecraft:water_breathing"),
 ("minecraft:awkward","minecraft:golden_carrot","minecraft:night_vision"),
 ("minecraft:awkward","minecraft:phantom_membrane","minecraft:slow_falling"),
 ("minecraft:awkward","minecraft:blaze_powder","minecraft:strength"),
 ("minecraft:awkward","minecraft:turtle_helmet","minecraft:turtle_master"),
 ("minecraft:awkward","minecraft:slime_block","minecraft:oozing"),
 ("minecraft:awkward","minecraft:stone","minecraft:infested"),
 ("minecraft:awkward","minecraft:wind_charge","minecraft:wind_charged"),
 ("minecraft:awkward","minecraft:cobweb","minecraft:weaving"),
 ("minecraft:swiftness","minecraft:glowstone_dust","minecraft:strong_swiftness"),
 ("minecraft:leaping","minecraft:glowstone_dust","minecraft:strong_leaping"),
 ("minecraft:healing","minecraft:glowstone_dust","minecraft:strong_healing"),
 ("minecraft:poison","minecraft:glowstone_dust","minecraft:strong_poison"),
 ("minecraft:regeneration","minecraft:glowstone_dust","minecraft:strong_regeneration"),
 ("minecraft:strength","minecraft:glowstone_dust","minecraft:strong_strength"),
 ("minecraft:swiftness","minecraft:redstone","minecraft:long_swiftness"),
 ("minecraft:leaping","minecraft:redstone","minecraft:long_leaping"),
 ("minecraft:poison","minecraft:redstone","minecraft:long_poison"),
 ("minecraft:regeneration","minecraft:redstone","minecraft:long_regeneration"),
 ("minecraft:strength","minecraft:redstone","minecraft:long_strength"),
 ("minecraft:fire_resistance","minecraft:redstone","minecraft:long_fire_resistance"),
 ("minecraft:water_breathing","minecraft:redstone","minecraft:long_water_breathing"),
 ("minecraft:night_vision","minecraft:redstone","minecraft:long_night_vision"),
 ("minecraft:slow_falling","minecraft:redstone","minecraft:long_slow_falling"),
 ("minecraft:swiftness","minecraft:fermented_spider_eye","minecraft:harming"),
 ("minecraft:poison","minecraft:fermented_spider_eye","minecraft:harming"),
 ("minecraft:healing","minecraft:fermented_spider_eye","minecraft:harming"),
 ("minecraft:night_vision","minecraft:fermented_spider_eye","minecraft:invisibility"),
];

fn codec_encode(v:&i32)->Result<Compound,AttachmentError>{
 let c:Compound=[("v".into(),Tag::Int(*v))].into();
 Ok(c)
}
fn codec_decode(c:&Compound)->Result<i32,AttachmentError>{
 match c.values().next(){Some(Tag::Int(v))=>Ok(*v),Some(Tag::Byte(v))=>Ok(*v as i32),Some(Tag::Short(v))=>Ok(*v as i32),_=>Err(AttachmentError::Decode)}
}
pub static PROGRESS:AttachmentType<i32>=AttachmentType{
 namespace:"touhou_little_maid",name:"brew_progress",default:||0,copy_on_death:false,
 codec:Some(AttachmentCodec{encode:codec_encode,decode:codec_decode}),sync:false,
};

fn progress(host:&mut dyn ServerHost,id:u32)->i32{
 PROGRESS.get_existing(host,Holder::Entity(id)).ok().flatten().unwrap_or(0)
}
fn set_progress(host:&mut dyn ServerHost,id:u32,v:i32){
 let _=PROGRESS.set(host,Holder::Entity(id),v.max(0));
}

fn cap_of(host:&dyn Host,data:&StackList<ItemResource>)->usize {
 maid_inventory::local_capacity(host,data)
}

fn potion_id(host:&dyn Host,stack:&ItemStack)->Option<String>{
 if stack.item().id(host)!="minecraft:potion" {return None}
 let name=ComponentId::new("minecraft:potion_contents")?;
 let Tag::Compound(c)=ItemResource::of(stack).value(host,&name)? else {return None};
 match c.get(&"potion".into())? {Tag::String(s)=>Some(s.to_string_lossy()),_=>None}
}

fn potion(host:&dyn Host,name:&str)->Option<ItemStack>{
 host.item_from_snbt(&format!("{{id:\"minecraft:potion\",count:1,components:{{\"minecraft:potion_contents\":{{potion:\"{name}\"}}}}}}"))
}

fn push(host:&mut dyn ServerHost,level:LevelRef,maid:EntityRef,stack:ItemStack){
 if let Some(left)=maid_inventory::store_loot(host,maid,stack) {
  if let Some(p)=maid.position(host) {let _=level.spawn_item(host,p[0],p[1]+0.6,p[2],left,10);}
 }
}

/// 从背包第 index 格取 1 个（用于按内容挑药水，不能只按 item id 取）。
fn take_slot_one(host:&mut dyn ServerHost,id:u32,index:usize)->Option<ItemStack>{
 let mut data=maid_inventory::storage(host,id).ok()?;
 let stack=peek(&data,index)?;
 let (r,n)=data[index].clone()?;
 data[index]=if n>1 {Some((r,n-1))} else {None};
 let mut one=stack.clone();
 one.set_count(1).ok()?;
 if maid_inventory::BAG.set(host,Holder::Entity(id),data).is_err(){return None}
 Some(one)
}

/// 底药水能接的下一味材料（背包里真有的第一个）。
fn next_mat(host:&mut dyn ServerHost,id:u32,base:&str)->Option<&'static str>{
 let data=maid_inventory::storage(host,id).ok()?;
 let cap=cap_of(host,&data);
 let present:Vec<String>=maid_inventory::bag_indices(cap).filter_map(|i|peek(&data,i)).map(|s|s.item().id(host)).collect();
 BREW.iter().filter(|(p,_,_)|*p==base).map(|(_,m,_)|*m).find(|m|present.iter().any(|n|n==m))
}

/// 附近 3 格内有没有水源（装水瓶用）。
fn water_near(host:&dyn Host,level:LevelRef,pos:[f64;3])->bool{
 let base=[pos[0].floor() as i32,pos[1].floor() as i32,pos[2].floor() as i32];
 for dy in -1..=1 {for dx in -3..=3 {for dz in -3..=3 {
  if level.block(host,[base[0]+dx,base[1]+dy,base[2]+dz]).is_some_and(|b|b.id(host)=="minecraft:water"){return true}
 }}}
 false
}

/// 每 10 tick 调用一次（dt=10）。
pub fn tick(host:&mut dyn ServerHost,level:LevelRef,id:u32,dt:i32){
 let Ok(mut data)=maid_inventory::storage(host,id) else {return};
 if peek(&data,maid_inventory::PACK_INDEX).is_none() {return}
 let Some(maid)=host.entity(id) else {return};
 // 1. 收货
 if let Some(out)=peek(&data,OUT) {
  if data.len()<=OUT {data.resize(OUT+1,None);}
  data[OUT]=None;
  let _=maid_inventory::BAG.set(host,Holder::Entity(id),data);
  push(host,level,maid,out);
  maid.play_sound(host,"minecraft:block.brewing_stand.brew",0.8,1.);
  data=maid_inventory::storage(host,id).unwrap_or_default();
 }
 // 2. 上底药水：优先挑背包里还能往下酿的那瓶
 if peek(&data,INPUT).is_none() {
  let cap=cap_of(host,&data);
  let mut pick=None;
  for i in maid_inventory::bag_indices(cap) {
   let Some(s)=peek(&data,i) else {continue};
   let Some(p)=potion_id(host,&s) else {continue};
   if next_mat(host,id,&p).is_some() {pick=Some(i);break}
  }
  if let Some(i)=pick {
   if let Some(one)=take_slot_one(host,id,i) {
    data=maid_inventory::storage(host,id).unwrap_or_default();
    if data.len()<=INPUT {data.resize(INPUT+1,None);}
    data[INPUT]=Some((ItemResource::of(&one),1));
    let _=maid_inventory::BAG.set(host,Holder::Entity(id),data.clone());
    set_progress(host,id,0);
   }
  } else if let Some(at)=maid.position(host) {
   // 没现成水瓶：玻璃瓶 + 身边水源现装一瓶。
   if maid_inventory::pack_has(host,id,"minecraft:glass_bottle") && water_near(host,level,at) {
    if maid_inventory::pack_take_one(host,id,"minecraft:glass_bottle").is_some() {
     if let Some(water)=potion(host,"minecraft:water") {
      data=maid_inventory::storage(host,id).unwrap_or_default();
      if data.len()<=INPUT {data.resize(INPUT+1,None);}
      data[INPUT]=Some((ItemResource::of(&water),1));
      let _=maid_inventory::BAG.set(host,Holder::Entity(id),data.clone());
      maid.play_sound(host,"minecraft:item.bottle.fill",0.7,1.);
      set_progress(host,id,0);
     }
    }
   }
  }
 }
 // 3. 上材料
 let base=peek(&data,INPUT).and_then(|s|potion_id(host,&s));
 if let Some(base)=base {
  if peek(&data,MAT).is_none() {
   if let Some(name)=next_mat(host,id,&base) {
    if let Some(one)=maid_inventory::pack_take_one(host,id,name) {
     data=maid_inventory::storage(host,id).unwrap_or_default();
     if data.len()<=MAT {data.resize(MAT+1,None);}
     data[MAT]=Some((ItemResource::of(&one),1));
     let _=maid_inventory::BAG.set(host,Holder::Entity(id),data.clone());
    }
   } else {
    // 这瓶药水没有能接的材料了：放回背包，别占着槽。
    if let Some(back)=peek(&data,INPUT) {
     if data.len()<=INPUT {data.resize(INPUT+1,None);}
     data[INPUT]=None;
     let _=maid_inventory::BAG.set(host,Holder::Entity(id),data.clone());
     push(host,level,maid,back);
    }
    set_progress(host,id,0);
    return
   }
  }
 }
 // 4. 推进酿造
 let has_work=peek(&data,INPUT).is_some() && peek(&data,MAT).is_some();
 if !has_work {set_progress(host,id,0);return}
 let p=progress(host,id)+dt.max(1);
 if p<TIME {
  set_progress(host,id,p);
  if p%100==0 {maid.play_sound(host,"minecraft:block.brewing_stand.brew",0.3,1.);}
  return
 }
 // 完成：底药水 + 材料 → 新药水
 let done=(|| -> Option<ItemStack> {
  let input=peek(&data,INPUT)?;
  let base=potion_id(host,&input)?;
  let mat=peek(&data,MAT)?;
  let mid=mat.item().id(host);
  let out=BREW.iter().find(|(p,m,_)|*p==base&&*m==mid).map(|(_,_,o)|*o)?;
  potion(host,&out)
 })();
 match done {
  Some(out) => {
   if data.len()<=INPUT {data.resize(INPUT+1,None);}
   if data.len()<=MAT {data.resize(MAT+1,None);}
   if data.len()<=OUT {data.resize(OUT+1,None);}
   data[INPUT]=None;data[MAT]=None;
   data[OUT]=Some((ItemResource::of(&out),1));
   let _=maid_inventory::BAG.set(host,Holder::Entity(id),data);
   set_progress(host,id,0);
  }
  None => {set_progress(host,id,0);}
 }
}
