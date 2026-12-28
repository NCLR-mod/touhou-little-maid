//! Server-side harvesting tasks. Only explicitly selected crops are modified.
use mod_api::*;
use super::maid_inventory as inv;

pub const MODES:[usize;18]=[8,9,10,12,13,14,15,18,20,11,16,17,19,21,22,23,24,25];
pub fn supported(mode:usize)->bool { MODES.contains(&mode) }
pub fn block_mode(mode:usize)->bool { matches!(mode,8|9|10|12|13|14|15|18|20|22) }
/// 解锁某工作模式所需的好感度等级（0~3，按 64/192/384 点划分）。
pub fn required_level(mode:usize)->usize {match mode{
 0..=3=>0, // follow/stand/sit and basic melee remain available
 4|5|8|9|10|12|13|14|15|17|18|19|22=>1,
 6|7|11|16|20|23|24=>2,
 21|25=>3,
 _=>3
}}
#[test]fn affinity_unlocks_progressively(){
 assert_eq!(required_level(0),0);assert_eq!(required_level(3),0);
 assert_eq!(required_level(8),1);assert_eq!(required_level(23),2);assert_eq!(required_level(25),3);
 assert!(MODES.iter().all(|m|required_level(*m)>0));
}

#[derive(Clone,Copy)]
pub struct Crop { pub replant:Option<&'static str> }

/// 原版 TallGrassBlock / FlowerBlock / DoublePlantBlock 覆盖的方块。
const GRASS:&[&str]=&[
 "minecraft:short_grass","minecraft:fern","minecraft:tall_grass","minecraft:large_fern",
 "minecraft:dandelion","minecraft:poppy","minecraft:blue_orchid","minecraft:allium","minecraft:azure_bluet",
 "minecraft:red_tulip","minecraft:orange_tulip","minecraft:white_tulip","minecraft:pink_tulip",
 "minecraft:oxeye_daisy","minecraft:cornflower","minecraft:lily_of_the_valley","minecraft:wither_rose",
 "minecraft:torchflower","minecraft:sunflower","minecraft:lilac","minecraft:rose_bush","minecraft:peony"
];

fn block_is(host:&dyn Host,level:LevelRef,pos:[i32;3],name:&str)->bool {
 level.block(host,pos).is_some_and(|b|b.id(host)==name)
}

/// 原版 TaskMelon：只收贴着结果藤的瓜，避免拆掉玩家摆的方块。
fn attached_fruit(host:&dyn Host,level:LevelRef,pos:[i32;3],name:&str)->bool {
 let stem=match name {"minecraft:melon"=>"minecraft:attached_melon_stem","minecraft:pumpkin"=>"minecraft:attached_pumpkin_stem",_=>return false};
 [[1,0,0],[-1,0,0],[0,0,1],[0,0,-1]].into_iter().any(|d|block_is(host,level,[pos[0]+d[0],pos[1]+d[1],pos[2]+d[2]],stem))
}

// Identify mature plants and avoid breaking the base of a sugar cane column.
fn crop(host:&dyn Host,level:LevelRef,pos:[i32;3],mode:usize)->Option<Crop> {
 let state=level.block_state(host,pos)?;
 let name=state.block().id(host);
 let age=||level.block_property(host,pos,"age").and_then(|s|s.parse::<u8>().ok());
 let replant=match (mode,name.as_str()) {
  (8,"minecraft:farmland") if block_is(host,level,[pos[0],pos[1]+1,pos[2]],"minecraft:air")=>None,
  (8,"minecraft:wheat") if age()?==7=>Some("minecraft:wheat_seeds"),
  (8,"minecraft:carrots") if age()?==7=>Some("minecraft:carrot"),
  (8,"minecraft:potatoes") if age()?==7=>Some("minecraft:potato"),
  (8,"minecraft:beetroots") if age()?==3=>Some("minecraft:beetroot_seeds"),
  (9,_) if attached_fruit(host,level,pos,&name)=>None,
  (10,"minecraft:cocoa") if age()?>=2=>None,
  // 原版收从下往上第二节（下方一节 + 再下方是土），上面那节会一起掉。
  (12,"minecraft:sugar_cane")
    if block_is(host,level,[pos[0],pos[1]-1,pos[2]],"minecraft:sugar_cane") => None,
  (13,"minecraft:beehive"|"minecraft:bee_nest") if level.block_property(host,pos,"honey_level").as_deref()==Some("5")=>None,
  (14,_) if GRASS.contains(&name.as_str())=>None,
  (15,"minecraft:snow")=>None,
  (20,"minecraft:fire"|"minecraft:soul_fire")=>None,
  (22,"minecraft:water") if block_is(host,level,[pos[0],pos[1]+1,pos[2]],"minecraft:air")=>None,
  (18,"minecraft:air") if level.brightness(host,LightLayer::Block,pos).is_some_and(|n|n<5)
    && level.block_face_sturdy(host,[pos[0],pos[1]-1,pos[2]],BlockFace::Up,SupportType::Full)==Some(true)=>None,
  _=>return None
 };
 Some(Crop{replant})
}

pub fn valid(host:&dyn Host,level:LevelRef,pos:[i32;3],mode:usize)->bool {
 crop(host,level,pos,mode).is_some()
}

const SEEDS:[(&str,&str);4]=[("minecraft:wheat_seeds","minecraft:wheat"),("minecraft:carrot","minecraft:carrots"),("minecraft:potato","minecraft:potatoes"),("minecraft:beetroot_seeds","minecraft:beetroots")];
fn seed(host:&mut dyn ServerHost,maid:EntityRef)->Option<(&'static str,&'static str)> {
 SEEDS.iter().copied().find(|(item,_)|inv::pack_has(host,maid.id(),item))
}
pub fn find(host:&mut dyn ServerHost,level:LevelRef,maid:EntityRef,at:[f64;3],mode:usize)->Option<[i32;3]> {
 let can_plant=mode==8 && seed(host,maid).is_some();
 let base=[at[0].floor() as i32,at[1].floor() as i32,at[2].floor() as i32];
 let mut best=None;let mut distance=f64::MAX;
 for dy in -2..=2 {for dx in -5..=5 {for dz in -5..=5 {
  let p=[base[0]+dx,base[1]+dy,base[2]+dz];
  let d=(p[0] as f64+0.5-at[0]).powi(2)+(p[1] as f64+0.5-at[1]).powi(2)+(p[2] as f64+0.5-at[2]).powi(2);
  if mode==8 && !can_plant && level.block(host,p).is_some_and(|b|b.id(host)=="minecraft:farmland"){continue}
  if d<distance && crop(host,level,p,mode).is_some(){best=Some(p);distance=d;}
 }}}
 best
}

pub fn harvest(host:&mut dyn ServerHost,level:LevelRef,maid:EntityRef,pos:[i32;3],mode:usize)->bool {
 let Some(plant)=crop(host,level,pos,mode)else{return false};
 if mode==8 && level.block(host,pos).is_some_and(|b|b.id(host)=="minecraft:farmland") {
  let Some((item,block))=seed(host,maid)else{return false};
  let Some(key)=host.block_key(block)else{return false};
  let Ok(state)=BlockState::of(&host.block_states(),key,&[])else{return false};
  let Some(stack)=inv::pack_take_one(host,maid.id(),item)else{return false};
  let above=[pos[0],pos[1]+1,pos[2]];
  if level.set_block(host,above,state,BlockUpdateFlags::NEIGHBORS|BlockUpdateFlags::CLIENTS)==Ok(true){return true}
  let _=inv::store_loot(host,maid,stack);return false
 }
 if mode==8 {
  let tool=host.living(maid).and_then(|l|l.equipment(host,EquipmentSlot::MainHand));
  let hoe=tool.as_ref().is_some_and(|t|t.item().id(host).ends_with("_hoe"));
  if hoe {
   // 原版锄头即破坏模式：连根拔起，掉落全部进女仆背包。
   let Ok(Some(drops))=level.destroy_block(host,pos,true,tool.as_ref(),true) else{return false};
   for stack in drops {
    let remaining=inv::store_loot(host,maid,stack);
    if let Some(s)=remaining {let _=level.spawn_item(host,pos[0] as f64+0.5,pos[1] as f64+0.5,pos[2] as f64+0.5,s,10);}
   }
   return true
  }
  // 原版普通收获：只取方块掉落物，作物本身留下并把 age 归 0。
  let Ok(Some(drops))=level.block_drops(host,pos,tool.as_ref(),Some(maid)) else{return false};
  if let Some(state)=level.block_state(host,pos) {
   let meta=host.block_states();
   if let Ok(young)=state.with(&meta,"age","0") {
    let _=level.set_block(host,pos,young,BlockUpdateFlags::NEIGHBORS|BlockUpdateFlags::CLIENTS);
   }
  }
  for stack in drops {
   let remaining=inv::store_loot(host,maid,stack);
   if let Some(s)=remaining {let _=level.spawn_item(host,pos[0] as f64+0.5,pos[1] as f64+0.5,pos[2] as f64+0.5,s,10);}
  }
  maid.play_sound(host,"minecraft:block.crop.break",0.7,1.);
  return true
 }
 if mode==13 {
  // 原版优先蜜脾（主手剪刀 3 个），否则用玻璃瓶收集蜂蜜。
  let equipped=host.living(maid).and_then(|l|l.equipment(host,EquipmentSlot::MainHand));
  let shears=equipped.as_ref().is_some_and(|t|t.item().id(host).ends_with("_shears"));
  let (item,count,sound)=if shears{
   ("minecraft:honeycomb",3,"minecraft:block.beehive.shear")
  }else{
   ("minecraft:honey_bottle",1,"minecraft:item.bottle.fill")
  };
  let bottle=if shears{None}else{
   let Some(b)=inv::pack_take_one(host,maid.id(),"minecraft:glass_bottle")else{return false};
   Some(b)
  };
  let Some(state)=level.block_state(host,pos)else{return false};
  let Ok(empty)=state.with(&host.block_states(),"honey_level","0")else{return false};
  let Some(key)=Identifier::parse_namespaced(item).and_then(|k|host.item_key(&k))else{return false};
  if level.set_block(host,pos,empty,BlockUpdateFlags::NEIGHBORS|BlockUpdateFlags::CLIENTS)!=Ok(true) {
   if let Some(b)=bottle {let _=inv::store_loot(host,maid,b);}
   return false
  }
  {let mut out=ItemStack::of(key);let _=out.set_count(count);
   if let Some(left)=inv::store_loot(host,maid,out) {
    let _=level.spawn_item(host,pos[0] as f64+0.5,pos[1] as f64+0.5,pos[2] as f64+0.5,left,10);
   }}
  if shears {
   // 剪刀掉一点耐久，与原版一致。
   if let Some(mut tool)=equipped {
    let max=match ItemResource::of(&tool).value(host,&ComponentId::new("minecraft:max_damage").unwrap()){Some(Tag::Int(n))=>n.max(1) as u32,_=>238};
    let damage=tool.damage().saturating_add(1);
    if let Some(l)=host.living(maid) {
     let next=if damage>=max{None}else{tool.set_damage(damage);Some(tool)};
     let _=l.set_equipment(host,EquipmentSlot::MainHand,next);
    }
   }
  }
  maid.play_sound(host,sound,0.8,1.);
  return true
 }
 if mode==15 {
  // 原版扫雪：持锹才掉雪球，空手只是清掉方块。
  let tool=host.living(maid).and_then(|l|l.equipment(host,EquipmentSlot::MainHand));
  let shovel=tool.as_ref().is_some_and(|t|t.item().id(host).ends_with("_shovel"));
  let Ok(Some(drops))=level.destroy_block(host,pos,shovel,tool.as_ref(),shovel) else{return false};
  for stack in drops {
   let remaining=inv::store_loot(host,maid,stack);
   if let Some(s)=remaining {let _=level.spawn_item(host,pos[0] as f64+0.5,pos[1] as f64+0.5,pos[2] as f64+0.5,s,10);}
  }
  return true
 }
 if mode==18 {
  if !inv::pack_has(host,maid.id(),"minecraft:torch"){return false}
  let Some(key)=host.block_key("minecraft:torch")else{return false};
  let Ok(torch)=BlockState::of(&host.block_states(),key,&[])else{return false};
  let Some(item)=inv::pack_take_one(host,maid.id(),"minecraft:torch")else{return false};
  if level.set_block(host,pos,torch,BlockUpdateFlags::NEIGHBORS|BlockUpdateFlags::CLIENTS)==Ok(true){return true}
  let _=inv::store_loot(host,maid,item);
  return false
 }
 if mode==20 {
  let equipped=host.living(maid).and_then(|l|l.equipment(host,EquipmentSlot::MainHand));
  let Some(mut tool)=equipped.filter(|t|t.item().id(host)=="touhou_little_maid:extinguisher") else {
   // 手上没有灭火器时，装备了水箱背包就用背包里的水灭火。
   return super::maid_tank::extinguish(host,level,maid,pos);
  };
  return host.transaction(|h,_|{
   // 原版是投掷灭火剂实体，落点周围一片火一起灭；这里按同样范围一次清掉。
   let mut any=false;
   for dy in -1..=2 {for dx in -2..=2 {for dz in -2..=2 {
    let p=[pos[0]+dx,pos[1]+dy,pos[2]+dz];
    if level.block(h,p).is_some_and(|b|matches!(b.id(h).as_str(),"minecraft:fire"|"minecraft:soul_fire"))
      && level.destroy_block(h,p,false,None,false).is_ok_and(|r|r.is_some()) {any=true;}
   }}}
   if !any {return Err(())}
   let damage=tool.damage().saturating_add(1);
   let next=if damage>=128{None}else{tool.set_damage(damage);Some(tool)};
   let ok=h.living(maid).is_some_and(|l|l.set_equipment(h,EquipmentSlot::MainHand,next)==Ok(true));
   if !ok{return Err(())}
   Ok::<(),()>(())
  }).is_ok()
 }
 if mode==9 {
  // 原版瓜类：主手带精准采集收西瓜时直接拿整块西瓜。
  let tool=host.living(maid).and_then(|l|l.equipment(host,EquipmentSlot::MainHand));
  let silk=tool.as_ref().is_some_and(|t|t.enchantments().iter().any(|(k,n)|k=="minecraft:silk_touch"&&*n>0));
  let is_melon=level.block(host,pos).is_some_and(|b|b.id(host)=="minecraft:melon");
  if silk && is_melon {
   if !level.destroy_block(host,pos,false,tool.as_ref(),false).is_ok_and(|r|r.is_some()){return false}
   if let Some(mut tool)=tool {
    let max=match ItemResource::of(&tool).value(host,&ComponentId::new("minecraft:max_damage").unwrap()){Some(Tag::Int(n))=>n.max(1) as u32,_=>250};
    let damage=tool.damage().saturating_add(1);
    if let Some(l)=host.living(maid) {
     let next=if damage>=max{None}else{tool.set_damage(damage);Some(tool)};
     let _=l.set_equipment(host,EquipmentSlot::MainHand,next);
    }
   }
   if let Some(key)=Identifier::parse_namespaced("minecraft:melon").and_then(|k|host.item_key(&k)) {
    if let Some(left)=inv::store_loot(host,maid,ItemStack::of(key)) {
     let _=level.spawn_item(host,pos[0] as f64+0.5,pos[1] as f64+0.5,pos[2] as f64+0.5,left,10);
    }
   }
   return true
  }
 }
 let state=level.block_state(host,pos);
 let young=if plant.replant.is_some() {
  let Some(state)=state else{return false};
  // Reset age while retaining orientation, especially for cocoa.
  let meta=host.block_states();
  let Ok(s)=state.with(&meta,"age","0")else{return false};Some(s)
 }else{None};
 let tool=host.living(maid).and_then(|l|l.equipment(host,EquipmentSlot::MainHand));
 let Ok(Some(mut drops))=level.destroy_block(host,pos,true,tool.as_ref(),true)else{return false};
 if let (Some(seed),Some(young))=(plant.replant,young) {
  if let Some(i)=drops.iter().position(|s|s.item().id(host)==seed) {
   // Plant only when the harvested drops contain a seed.
   if level.set_block(host,pos,young,BlockUpdateFlags::NEIGHBORS|BlockUpdateFlags::CLIENTS)==Ok(true) {
    let n=drops[i].count();
    if n<=1 {drops.remove(i);}else{let _=drops[i].set_count(n-1);}
   }
  }
 }
 for stack in drops {
  let remaining=inv::store_loot(host,maid,stack);
  if let Some(s)=remaining {let _=level.spawn_item(host,pos[0] as f64+0.5,pos[1] as f64+0.5,pos[2] as f64+0.5,s,10);}
 }
 true
}

/// 某个工作模式要求的工具（原版 onFunctionCallSwitch 的 required item）。
fn wanted(mode:usize)->&'static [&'static str] {
 match mode {
  // 攻击模式：按原版优先级从背包里挑最好的近战武器（先剑后斧）。
  3=>&[
   "minecraft:netherite_sword","minecraft:diamond_sword","minecraft:iron_sword",
   "minecraft:stone_sword","minecraft:wooden_sword","minecraft:golden_sword",
   "minecraft:netherite_axe","minecraft:diamond_axe","minecraft:iron_axe",
   "minecraft:stone_axe","minecraft:wooden_axe","minecraft:golden_axe",
  ],
  4=>&["minecraft:bow"],
  5=>&["minecraft:crossbow"],
  6=>&["touhou_little_maid:hakurei_gohei","touhou_little_maid:sanae_gohei"],
  7=>&["minecraft:trident"],
  11=>&["minecraft:shears"],
  13=>&["minecraft:shears"],
  20=>&["touhou_little_maid:extinguisher"],
  22=>&["minecraft:fishing_rod"],
  _=>&[]
 }
}

/// 原版 TaskEquipUtil：切到需要工具的工作模式时，自动把背包里的工具换到主手。
pub fn equip_for(host:&mut dyn ServerHost,maid:EntityRef,mode:usize)->bool {
 let want=wanted(mode);
 if want.is_empty(){return false}
 let Some(l)=host.living(maid)else{return false};
 if let Some(held)=l.equipment(host,EquipmentSlot::MainHand) {
  let id=held.item().id(host);
  if want.contains(&id.as_str()){return false}
 }
 for item in want {
  let Some(stack)=inv::pack_take_one(host,maid.id(),item) else{continue};
  let hurt=stack.clone();
  let old=host.living(maid).and_then(|l|l.equipment(host,EquipmentSlot::MainHand));
  if host.living(maid).is_some_and(|l|l.set_equipment(host,EquipmentSlot::MainHand,Some(stack))==Ok(true)) {
   if let Some(old)=old {let _=inv::store_loot(host,maid,old);}
   return true
  }
  let _=inv::store_loot(host,maid,hurt);
  return false
 }
 false
}

/// Whether the chosen block task has the supplies it needs.
pub fn ready(host:&mut dyn ServerHost,maid:EntityRef,mode:usize)->bool {
 if mode==20{return host.living(maid).and_then(|l|l.equipment(host,EquipmentSlot::MainHand)).is_some_and(|s|s.item().id(host)=="touhou_little_maid:extinguisher")}
 if mode==22{return host.living(maid).and_then(|l|l.equipment(host,EquipmentSlot::MainHand)).is_some_and(|s|s.item().id(host)=="minecraft:fishing_rod")}
 if mode==18 {inv::pack_has(host,maid.id(),"minecraft:torch")}
 else if mode==13 {
  host.living(maid).and_then(|l|l.equipment(host,EquipmentSlot::MainHand)).is_some_and(|s|s.item().id(host).ends_with("_shears"))
   || inv::pack_has(host,maid.id(),"minecraft:glass_bottle")
 }
 else {true}
}
/// Permit a ray that reaches the target block itself.
pub fn reachable(host:&dyn Host,level:LevelRef,from:[f64;3],pos:[i32;3])->bool {
 let to=[pos[0] as f64+0.5,pos[1] as f64+0.5,pos[2] as f64+0.5];
 level.clip(host,from,to,ClipBlock::Outline,ClipFluid::None)
  .is_some_and(|h|!h.world_border&&(h.miss||h.block==pos))
}

pub fn fish(host:&mut dyn ServerHost,level:LevelRef,maid:EntityRef,pos:[i32;3])->bool {
 if !ready(host,maid,22)||!valid(host,level,pos,22){return false}
 let rod=host.living(maid).and_then(|l|l.equipment(host,EquipmentSlot::MainHand));
 let at=[pos[0] as f64+0.5,pos[1] as f64+0.5,pos[2] as f64+0.5];
 let Ok(Some(loot))=level.roll_loot(host,"minecraft:gameplay/fishing",at,rod.as_ref(),Some(maid))else{return false};
 for stack in loot {
  if let Some(left)=inv::store_loot(host,maid,stack){let _=level.spawn_item(host,at[0],at[1]+1.,at[2],left,10);}
 }
 maid.play_sound(host,"minecraft:entity.fishing_bobber.retrieve",0.8,1.);
 true
}
