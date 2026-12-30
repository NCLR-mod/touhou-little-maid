//! Server-side harvesting tasks. Only explicitly selected crops are modified.
use mod_api::*;
use super::maid_inventory as inv;

pub const MODES:[usize;18]=[8,9,10,12,13,14,15,18,20,11,16,17,19,21,22,23,24,25];
pub fn supported(mode:usize)->bool { MODES.contains(&mode) }
pub fn block_mode(mode:usize)->bool { matches!(mode,8|9|10|12|13|14|15|18|20) }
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

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
enum Job{Harvest,FarmPlant(FarmSoil),CocoaPlant(&'static str),CanePlant}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
enum FarmSoil{Farmland,SoulSand}
#[derive(Clone,Copy,Default)]
struct PlantSupply{regular:bool,wart:bool,other:bool}
fn farm_soil(block:&str,supply:PlantSupply)->Option<FarmSoil>{match block{
 "minecraft:farmland" if supply.regular=>Some(FarmSoil::Farmland),
 "minecraft:soul_sand" if supply.wart=>Some(FarmSoil::SoulSand),
 _=>None
}}
const WART:&str="minecraft:nether_wart";
fn wart_mature(age:Option<u8>)->bool{age==Some(3)}
const HORIZONTAL:[([i32;3],&str);4]=[([0,0,-1],"north"),([0,0,1],"south"),([-1,0,0],"west"),([1,0,0],"east")];
fn offset(p:[i32;3],d:[i32;3])->[i32;3]{std::array::from_fn(|i|p[i]+d[i])}
fn center(p:[i32;3])->[f64;3]{p.map(|v|v as f64+0.5)}
fn cocoa_face(mut support:impl FnMut([i32;3])->bool)->Option<&'static str>{HORIZONTAL.into_iter().find_map(|(d,f)|support(d).then_some(f))}
fn cane_second(this:bool,below:bool,soil:bool)->bool{this&&below&&soil}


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

// Use the merged original block/fluid tags rather than guessing soil IDs.
fn in_tag(h:&dyn Host,l:LevelRef,p:[i32;3],tag:&str)->bool{
 l.block(h,p).is_some_and(|b|h.block_in_tag(b,tag)==Some(true))
}
fn cane_soil(h:&dyn Host,l:LevelRef,p:[i32;3])->bool{in_tag(h,l,p,"minecraft:dirt")||in_tag(h,l,p,"minecraft:sand")}
fn cane_water(h:&dyn Host,l:LevelRef,p:[i32;3])->bool{
 HORIZONTAL.into_iter().any(|(d,_)|{
  let n=offset(p,d);block_is(h,l,n,"minecraft:frosted_ice")||
  l.fluid_state(h,n).is_some_and(|f|h.fluid_in_tag(&f.fluid.id(h),"minecraft:water")==Some(true))
 })
}
fn plant_space(h:&dyn Host,l:LevelRef,p:[i32;3])->bool{
 if !l.is_loaded(h,p){return false}
 let Some(s)=l.block_state(h,p)else{return false};
 h.block_states().replaceable(s)==Some(true)&&
 !matches!(s.block().id(h).as_str(),"minecraft:water"|"minecraft:lava")&&
 l.fluid_state(h,p).is_none_or(|f|f.fluid.id(h)=="minecraft:empty")
}
// Original MaidTorchMoveTask uses maximum LOCAL raw brightness <9, not
// only block light. Native sky darkening includes dimension/time/weather.
fn torch_dark(block:Option<i32>,sky:Option<i32>,darken:Option<i32>)->bool{
 let (Some(block),Some(sky),Some(darken))=(block,sky,darken)else{return false};
 (0..=15).contains(&block)&&(0..=15).contains(&sky)&&(0..=15).contains(&darken)
  && block.max((sky-darken).max(0))<9
}
fn torch_site(h:&dyn Host,l:LevelRef,p:[i32;3])->bool{
 if !l.is_loaded(h,p){return false}
 let below=offset(p,[0,-1,0]);
 if !l.is_loaded(h,below){return false}
 let Some(state)=l.block_state(h,p)else{return false};
 if h.block_states().replaceable(state)!=Some(true)
  || !l.fluid_state(h,p).is_some_and(|f|f.fluid.id(h)=="minecraft:empty")
  || l.block_face_sturdy(h,below,BlockFace::Up,SupportType::Center)!=Some(true){return false}
 torch_dark(l.brightness(h,LightLayer::Block,p),l.brightness(h,LightLayer::Sky,p),l.get_sky_darken(h))
}
const TORCH:&str="minecraft:torch";
fn supply_hands(h:&dyn ServerHost,m:EntityRef,item:&str)->Option<(EquipmentSlot,ItemStack)>{
 let living=h.living(m)?;
 [EquipmentSlot::MainHand,EquipmentSlot::OffHand].into_iter()
  .find_map(|slot|living.equipment(h,slot).filter(|s|s.count()>0&&s.item().id(h)==item).map(|s|(slot,s)))
}
pub(crate) fn supply_ready(h:&mut dyn ServerHost,m:EntityRef,item:&str)->bool{
 inv::pack_has(h,m.id(),item)||supply_hands(h,m,item).is_some()
}
fn torch_ready(h:&mut dyn ServerHost,m:EntityRef)->bool{supply_ready(h,m,TORCH)}
pub(crate) struct SupplyDebit{one:ItemStack,hand:Option<(EquipmentSlot,ItemStack,Option<ItemStack>)>}
pub(crate) fn take_supply(h:&mut dyn ServerHost,m:EntityRef,item:&str)->Option<SupplyDebit>{
 // Original getAvailableInv(false): backpack first, then both hands.
 if inv::pack_has(h,m.id(),item){
  return inv::pack_take_one(h,m.id(),item).map(|one|SupplyDebit{one,hand:None})
 }
 let (slot,before)=supply_hands(h,m,item)?;
 let mut one=before.clone();one.set_count(1).ok()?;
 let after=if before.count()==1{None}else{let mut stack=before.clone();stack.set_count(before.count()-1).ok()?;Some(stack)};
 let living=h.living(m)?;
 if living.equipment(h,slot).as_ref()!=Some(&before)||living.set_equipment(h,slot,after.clone())!=Ok(true){return None}
 Some(SupplyDebit{one,hand:Some((slot,before,after))})
}
pub(crate) fn refund_supply(h:&mut dyn ServerHost,l:LevelRef,m:EntityRef,p:[i32;3],debit:SupplyDebit){
 if let Some((slot,before,after))=debit.hand {
  if let Some(living)=h.living(m){
   if living.equipment(h,slot)==after&&living.set_equipment(h,slot,Some(before))==Ok(true){return}
  }
 }
 // A failed placement may have filled the freed slot via another hook.
 store_or_drop(h,l,m,p,debit.one);
}
fn mature(h:&dyn Host,l:LevelRef,p:[i32;3],mode:usize)->bool{
 if mode==18{return torch_site(h,l,p)}
 let Some(state)=l.block_state(h,p)else{return false};
 let name=state.block().id(h);
 let age=||l.block_property(h,p,"age").and_then(|s|s.parse::<u8>().ok());
 match (mode,name.as_str()){
  (8,"minecraft:wheat"|"minecraft:carrots"|"minecraft:potatoes")=>age()==Some(7),
  (8,"minecraft:beetroots")=>age()==Some(3),
  (8,WART)=>wart_mature(age()),
  (9,_)=>attached_fruit(h,l,p,&name),
  (10,"minecraft:cocoa")=>age().is_some_and(|a|a>=2),
  (12,"minecraft:sugar_cane")=>cane_second(true,block_is(h,l,offset(p,[0,-1,0]),"minecraft:sugar_cane"),cane_soil(h,l,offset(p,[0,-2,0]))),
  (13,"minecraft:beehive"|"minecraft:bee_nest")=>l.block_property(h,p,"honey_level").as_deref()==Some("5"),
  (14,_)=>GRASS.contains(&name.as_str()),
  (15,"minecraft:snow")=>true,
  (20,"minecraft:fire"|"minecraft:soul_fire")=>true,
  _=>false
 }
}
const SEEDS:[(&str,&str);4]=[("minecraft:wheat_seeds","minecraft:wheat"),("minecraft:carrot","minecraft:carrots"),("minecraft:potato","minecraft:potatoes"),("minecraft:beetroot_seeds","minecraft:beetroots")];
fn seed(host:&mut dyn ServerHost,maid:EntityRef,soil:FarmSoil)->Option<(&'static str,&'static str)>{
 match soil{
  FarmSoil::Farmland=>SEEDS.iter().copied().find(|(item,_)|supply_ready(host,maid,item)),
  FarmSoil::SoulSand=>supply_ready(host,maid,WART).then_some((WART,WART))
 }
}
fn can_seed(h:&mut dyn ServerHost,m:EntityRef,mode:usize)->PlantSupply{match mode{
 8=>PlantSupply{regular:seed(h,m,FarmSoil::Farmland).is_some(),wart:supply_ready(h,m,WART),other:false},
 10=>PlantSupply{other:supply_ready(h,m,"minecraft:cocoa_beans"),..Default::default()},
 12=>PlantSupply{other:supply_ready(h,m,"minecraft:sugar_cane"),..Default::default()},
 _=>PlantSupply::default()
}}
fn job(h:&dyn Host,l:LevelRef,p:[i32;3],mode:usize,plant:PlantSupply,home:Option<[f64;3]>)->Option<Job>{
 if !l.is_loaded(h,p)||!inv::home_allows(home,center(p)){return None}
 if mature(h,l,p,mode){return Some(Job::Harvest)}
 match mode{
  8 if (plant.regular||plant.wart)&&inv::home_allows(home,center(offset(p,[0,1,0])))&&plant_space(h,l,offset(p,[0,1,0]))=>{
   let soil=l.block(h,p)?.id(h);farm_soil(&soil,plant).map(Job::FarmPlant)
  }
  10 if plant.other&&plant_space(h,l,p)=>cocoa_face(|d|in_tag(h,l,offset(p,d),"minecraft:jungle_logs")).map(Job::CocoaPlant),
  12 if plant.other&&plant_space(h,l,p)&&cane_soil(h,l,offset(p,[0,-1,0]))&&cane_water(h,l,offset(p,[0,-1,0]))=>Some(Job::CanePlant),
  _=>None
 }
}
pub fn valid(h:&mut dyn ServerHost,l:LevelRef,m:EntityRef,p:[i32;3],mode:usize,home:Option<[f64;3]>)->bool{
 let plant=can_seed(h,m,mode);job(h,l,p,mode,plant,home).is_some()
}
pub fn find(h:&mut dyn ServerHost,l:LevelRef,m:EntityRef,at:[f64;3],mode:usize,home:Option<[f64;3]>)->Option<[i32;3]>{
 let plant=can_seed(h,m,mode);
 let base=at.map(|v|v.floor() as i32);
 let mut best=None;let mut distance=f64::MAX;
 for dy in -2..=2{for dx in -5..=5{for dz in -5..=5{
  let p=offset(base,[dx,dy,dz]);let d=(0..3).map(|i|(center(p)[i]-at[i]).powi(2)).sum::<f64>();
  if d<distance&&job(h,l,p,mode,plant,home).is_some(){best=Some(p);distance=d;}
 }}}
 best
}
fn store_or_drop(h:&mut dyn ServerHost,l:LevelRef,m:EntityRef,p:[i32;3],stack:ItemStack){
 if let Some(s)=inv::store_loot(h,m,stack){let at=center(p);let _=l.spawn_item(h,at[0],at[1],at[2],s,10);}
}
fn plant(h:&mut dyn ServerHost,l:LevelRef,m:EntityRef,p:[i32;3],action:Job)->bool{
 let (item,block,dest,facing)=match action{
  Job::FarmPlant(soil)=>{let Some((i,b))=seed(h,m,soil)else{return false};(i,b,offset(p,[0,1,0]),None)},
  Job::CocoaPlant(face)=>("minecraft:cocoa_beans","minecraft:cocoa",p,Some(face)),
  Job::CanePlant=>("minecraft:sugar_cane","minecraft:sugar_cane",p,None),
  Job::Harvest=>return false
 };
 let Some(key)=h.block_key(block)else{return false};
 let Ok(mut state)=BlockState::of(&h.block_states(),key,&[])else{return false};
 if let Some(face)=facing{
  let Ok(s)=state.with(&h.block_states(),"facing",face)else{return false};state=s;
 }
 if !plant_space(h,l,dest){return false}
 let Some(paid)=take_supply(h,m,item)else{return false};
 // Recheck crop support after the real inventory withdrawal.
 let still_valid=match action{
  Job::FarmPlant(FarmSoil::Farmland)=>block_is(h,l,p,"minecraft:farmland"),
  Job::FarmPlant(FarmSoil::SoulSand)=>block_is(h,l,p,"minecraft:soul_sand"),
  Job::CocoaPlant(face)=>HORIZONTAL.into_iter().any(|(d,f)|f==face&&in_tag(h,l,offset(p,d),"minecraft:jungle_logs")),
  Job::CanePlant=>cane_soil(h,l,offset(p,[0,-1,0]))&&cane_water(h,l,offset(p,[0,-1,0])),
  Job::Harvest=>false
 };
 if still_valid&&plant_space(h,l,dest)&&l.set_block(h,dest,state,BlockUpdateFlags::NEIGHBORS|BlockUpdateFlags::CLIENTS)==Ok(true){
  if facing.is_some(){m.play_sound(h,"minecraft:block.wood.place",0.8,0.8);}
  return true
 }
 // No successful placement: recover the exact original item (including
 // components), even if another hook filled the freed slot.
 refund_supply(h,l,m,dest,paid);false
}
fn is_shears(h:&dyn Host,s:&ItemStack)->bool{
 let id=s.item().id(h);id=="minecraft:shears"||id.ends_with("_shears")
}
fn wear(h:&mut dyn ServerHost,l:LevelRef,m:EntityRef,tool:ItemStack){
 if let Some(living)=h.living(m){
  if living.equipment(h,EquipmentSlot::MainHand).as_ref()==Some(&tool){
   if let Ok(next)=tool.hurt_and_break(h,l,1,None){
    if next.as_ref()!=Some(&tool){let _=living.set_equipment(h,EquipmentSlot::MainHand,next);}
   }
  }
 }
}
struct HoneyPlan{before:StackList<ItemResource>,bag:StackList<ItemResource>,tool:Option<ItemStack>,sound:&'static str}
fn honey_plan(h:&mut dyn ServerHost,m:EntityRef)->Option<HoneyPlan>{
 let data=inv::storage(h,m.id()).ok()?;
 let tool=h.living(m).and_then(|l|l.equipment(h,EquipmentSlot::MainHand)).filter(|s|is_shears(h,s));
 if let Some(tool)=tool{
  if let Some(key)=Identifier::parse_namespaced("minecraft:honeycomb").and_then(|k|h.item_key(&k)){
   let mut out=ItemStack::of(key);out.set_count(3).ok()?;
   if let Some(bag)=inv::plan_local_exchange(h,&data,&out,None){return Some(HoneyPlan{before:data,bag,tool:Some(tool),sound:"minecraft:block.beehive.shear"})}
  }
 }
 let key=Identifier::parse_namespaced("minecraft:honey_bottle").and_then(|k|h.item_key(&k))?;
 let out=ItemStack::of(key);let bag=inv::plan_local_exchange(h,&data,&out,Some("minecraft:glass_bottle"))?;
 Some(HoneyPlan{before:data,bag,tool:None,sound:"minecraft:item.bottle.fill"})
}
pub fn harvest(host:&mut dyn ServerHost,level:LevelRef,maid:EntityRef,pos:[i32;3],mode:usize,home:Option<[f64;3]>)->bool{
 let can_plant=can_seed(host,maid,mode);
 let Some(action)=job(host,level,pos,mode,can_plant,home)else{return false};
 if action!=Job::Harvest{return plant(host,level,maid,pos,action)}
 if mode==8{
  let tool=host.living(maid).and_then(|l|l.equipment(host,EquipmentSlot::MainHand));
  let hoe=tool.as_ref().is_some_and(|t|t.item().id(host).ends_with("_hoe"));
  if hoe{
   // Original generic maid destroy uses an empty loot tool.
   let Ok(Some(drops))=level.destroy_block(host,pos,true,None,true)else{return false};
   for stack in drops{store_or_drop(host,level,maid,pos,stack);}
   // The next work scan plants from actual harvested seeds; never free seeds.
   return true
  }
  let Some(state)=level.block_state(host,pos)else{return false};
  let Ok(young)=state.with(&host.block_states(),"age","0")else{return false};
  // Original NetherWartCropHandler: non-hoe harvest returns exactly one
  // wart while resetting age; ordinary crops use native loot.
  let drops=if state.block().id(host)==WART{
   let Some(key)=Identifier::parse_namespaced(WART).and_then(|key|host.item_key(&key))else{return false};
   vec![ItemStack::of(key)]
  }else{
   let Ok(Some(drops))=level.block_drops(host,pos,tool.as_ref(),Some(maid))else{return false};drops
  };
  // Never grant rolled loot unless the same mature crop was reset successfully.
  if level.block_state(host,pos)!=Some(state)||level.set_block(host,pos,young,BlockUpdateFlags::NEIGHBORS|BlockUpdateFlags::CLIENTS)!=Ok(true){return false}
  for stack in drops{store_or_drop(host,level,maid,pos,stack);}
  maid.play_sound(host,"minecraft:block.crop.break",0.7,1.);
  return true
 }
 if mode==13{
  let Some(plan)=honey_plan(host,maid)else{return false};
  let Some(state)=level.block_state(host,pos)else{return false};
  let Ok(empty)=state.with(&host.block_states(),"honey_level","0")else{return false};
  if level.set_block(host,pos,empty,BlockUpdateFlags::NEIGHBORS|BlockUpdateFlags::CLIENTS)!=Ok(true){return false}
  // One saved bag write represents both output and bottle debit. Terrain
  // is not covered by SDK item transactions; compensate only if the hive
  // still has precisely our reset state, not someone else's block.
  if !inv::storage(host,maid.id()).is_ok_and(|now|inv::storage_unchanged(&now,&plan.before))
    || inv::BAG.set(host,Holder::Entity(maid.id()),plan.bag).is_err(){
   if level.block_state(host,pos)==Some(empty){let _=level.set_block(host,pos,state,BlockUpdateFlags::NEIGHBORS|BlockUpdateFlags::CLIENTS);}
   return false
  }
  if let Some(tool)=plan.tool{wear(host,level,maid,tool);}
  maid.play_sound(host,plan.sound,0.8,1.);
  return true
 }
 if mode==15{
  let tool=host.living(maid).and_then(|l|l.equipment(host,EquipmentSlot::MainHand));
  let shovel=tool.as_ref().is_some_and(|t|t.item().id(host).ends_with("_shovel"));
  // Native loot needs the real shovel to provide the expected snowballs.
  let Ok(Some(drops))=level.destroy_block(host,pos,shovel,tool.as_ref(),shovel)else{return false};
  for stack in drops{store_or_drop(host,level,maid,pos,stack);}
  if let Some(tool)=tool.filter(|_|shovel){wear(host,level,maid,tool);}
  return true
 }
 if mode==18{
  let Some(key)=host.block_key(TORCH)else{return false};
  let Ok(torch)=BlockState::of(&host.block_states(),key,&[])else{return false};
  let Some(before)=level.block_state(host,pos)else{return false};
  let Some(debit)=take_supply(host,maid,TORCH)else{return false};
  // Revalidate the original target after a real inventory withdrawal:
  // another maid or hook may have lit or replaced this position.
  if level.block_state(host,pos)==Some(before)&&torch_site(host,level,pos)
   &&level.set_block(host,pos,torch,BlockUpdateFlags::NEIGHBORS|BlockUpdateFlags::CLIENTS)==Ok(true){
    maid.play_sound(host,"minecraft:block.wood.place",1.,0.8);return true
  }
  refund_supply(host,level,maid,pos,debit);return false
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
 if mode==9{
  let tool=host.living(maid).and_then(|l|l.equipment(host,EquipmentSlot::MainHand));
  let silk=tool.as_ref().is_some_and(|t|t.enchantments().iter().any(|(k,n)|k=="minecraft:silk_touch"&&*n>0));
  if silk&&block_is(host,level,pos,"minecraft:melon"){
   let Some(key)=Identifier::parse_namespaced("minecraft:melon").and_then(|k|host.item_key(&k))else{return false};
   if !level.destroy_block(host,pos,false,None,false).is_ok_and(|r|r.is_some()){return false}
   if let Some(tool)=tool{wear(host,level,maid,tool);}
   store_or_drop(host,level,maid,pos,ItemStack::of(key));return true
  }
 }
 // Original generic harvest uses empty-hand loot (special mode logic above).
 let tool=if matches!(mode,9|10|12){None}else{host.living(maid).and_then(|l|l.equipment(host,EquipmentSlot::MainHand))};
 let Ok(Some(drops))=level.destroy_block(host,pos,true,tool.as_ref(),true)else{return false};
 for stack in drops{store_or_drop(host,level,maid,pos,stack);}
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
 if mode==18 {torch_ready(host,maid)}
 else if mode==13 {honey_plan(host,maid).is_some()}
 else {true}
}
/// Permit a ray that reaches the target block itself.
pub fn reachable(host:&dyn Host,level:LevelRef,from:[f64;3],pos:[i32;3])->bool {
 let to=[pos[0] as f64+0.5,pos[1] as f64+0.5,pos[2] as f64+0.5];
 level.clip(host,from,to,ClipBlock::Outline,ClipFluid::None)
  .is_some_and(|h|!h.world_border&&(h.miss||h.block==pos))
}

#[test]fn original_cocoa_facing_points_toward_support(){
 for (offset,expected) in HORIZONTAL{
  assert_eq!(cocoa_face(|d|d==offset),Some(expected));
 }
 assert_eq!(cocoa_face(|_|false),None);
 assert_eq!(cocoa_face(|d|d==[0,1,0]),None);
}
#[test]fn original_cane_cut_must_be_second_segment(){
 assert!(cane_second(true,true,true));
 assert!(!cane_second(true,true,false)); // top segment of 3-high cane
 assert!(!cane_second(true,false,true)); // base segment
 assert!(!cane_second(false,true,true));
}

#[test]fn original_local_torch_brightness(){
 assert!(!torch_dark(Some(0),Some(15),Some(0))); // daylight, no torch spam
 assert!(torch_dark(Some(0),Some(15),Some(11))); // night, raw sky 4
 assert!(torch_dark(Some(8),Some(0),Some(0)));
 assert!(!torch_dark(Some(9),Some(0),Some(0)));
 assert!(!torch_dark(Some(1),Some(8),None)); // unknown native light never place
 assert!(!torch_dark(Some(1),Some(16),Some(0)));
}

#[test]fn original_wart_soil_and_harvest_age(){
 let both=PlantSupply{regular:true,wart:true,other:false};
 assert_eq!(farm_soil("minecraft:soul_sand",both),Some(FarmSoil::SoulSand));
 assert_eq!(farm_soil("minecraft:farmland",both),Some(FarmSoil::Farmland));
 assert_eq!(farm_soil("minecraft:soul_soil",both),None);
 assert_eq!(farm_soil("minecraft:soul_sand",PlantSupply{regular:true,..Default::default()}),None);
 assert_eq!(farm_soil("minecraft:farmland",PlantSupply{wart:true,..Default::default()}),None);
 assert!(wart_mature(Some(3)));
 for age in [None,Some(0),Some(1),Some(2),Some(4)]{assert!(!wart_mature(age));}
}
