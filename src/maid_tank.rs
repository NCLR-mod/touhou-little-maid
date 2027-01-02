//! 水箱背包：装水量存在实体附件里（mB，上限 4000）。
//! 泡在水里每 10 tick 补 250 mB；灭火模式每次消耗 100 mB。
use mod_api::*;
use super::maid_inventory;

// Original TankBackpackData.CAPACITY = 10 * bucket volume.
pub const CAP:i32=10_000;
pub const BUCKET:i32=1000;
const REFILL:i32=250;
pub const USE_COST:i32=100;

fn codec_encode(v:&i32)->Result<Compound,AttachmentError>{
    let c:Compound=[("v".into(),Tag::Int(*v))].into();
    Ok(c)
}
fn codec_decode(c:&Compound)->Result<i32,AttachmentError>{
    match c.values().next(){Some(Tag::Int(v))=>Ok(*v),Some(Tag::Byte(v))=>Ok(*v as i32),Some(Tag::Short(v))=>Ok(*v as i32),_=>Err(AttachmentError::Decode)}
}
pub static WATER:AttachmentType<i32>=AttachmentType{
    namespace:"touhou_little_maid",name:"tank_water",default:||0,copy_on_death:true,
    codec:Some(AttachmentCodec{encode:codec_encode,decode:codec_decode}),sync:false,
};

// The original ItemTankBackpack stores the Forge FluidStack in Tanks.
// Preserve unrelated custom_data and all other item components. The port
// supports water only; unsupported/malformed fluids must not be silently lost.
pub(crate) fn is_tank(h:&dyn Host,s:&ItemStack)->bool{
 s.item().id(h)=="touhou_little_maid:tank_backpack"
}
fn custom(h:&dyn Host,s:&ItemStack)->Option<Compound>{
 match ItemResource::of(s).value(h,&ComponentId::new("minecraft:custom_data")?){
  None=>Some(Compound::new()),Some(Tag::Compound(c))=>Some(c),_=>None
 }
}
pub(crate) fn payload(h:&dyn Host,s:&ItemStack)->Option<i32>{
 let c=custom(h,s)?;
 let Some(tag)=c.get(&"Tanks".into())else{return Some(0)};
 let Tag::Compound(t)=tag else{return None};
 // Unknown keys, including fluid-specific Tag, cannot be represented here.
 if t.len()!=2{return None}
 let (Some(Tag::String(fluid)),Some(Tag::Int(amount)))=(t.get(&"FluidName".into()),t.get(&"Amount".into()))else{return None};
 if !(0..=CAP).contains(amount){return None}
 match fluid.to_string_lossy().as_str(){"minecraft:water"=>Some(*amount),"minecraft:empty" if *amount==0=>Some(0),_=>None}
}
pub(crate) fn with_payload(h:&dyn Host,s:&ItemStack,amount:Option<i32>)->Option<ItemStack>{
 if !is_tank(h,s){return None}
 payload(h,s)?;
 let mut custom=custom(h,s)?;
 match amount{
  None=>{custom.remove(&"Tanks".into());},
  Some(n) if (0..=CAP).contains(&n)=>{
   let tank:Compound=[("FluidName".into(),Tag::String(if n==0{"minecraft:empty"}else{"minecraft:water"}.into())),("Amount".into(),Tag::Int(n))].into();
   custom.insert("Tanks".into(),Tag::Compound(tank));
  }
  _=>return None,
 }
 let mut next=s.clone();let mut patch=s.components().map(|p|p.as_nbt().clone()).unwrap_or_default();
 patch.insert("minecraft:custom_data".into(),Tag::Compound(custom));
 next.set_components(patch).ok()?;next.set_count(1).ok()?;
 Some(next)
}
pub(crate) fn combined_water(encoded:i32,saved:i32)->Option<i32>{
 if !(0..=CAP).contains(&encoded)||!(0..=CAP).contains(&saved)||encoded>0&&saved>0{return None}
 Some(encoded.max(saved))
}
pub fn tooltip(h:&dyn ClientHost,s:&ItemStack,lines:&mut Vec<(Text,u32)>){
 if !is_tank(h,s){return}
 if let Some(n)=payload(h,s){
  let text=if n==0{Text::translate("tooltips.touhou_little_maid.tank_backpack.empty_fluid",vec![])}
  else{Text::translate("tooltips.touhou_little_maid.tank_backpack.fluid",vec![Text::translate("block.minecraft.water",vec![]),Text::literal(n.to_string())])};
  lines.push((text,0xffaaaaaa));
 }
}
pub fn water(host:&mut dyn ServerHost,id:u32)->i32{
    WATER.get_existing(host,Holder::Entity(id)).ok().flatten().unwrap_or(0).clamp(0,CAP)
}
fn put(host:&mut dyn ServerHost,id:u32,v:i32){let _=WATER.set(host,Holder::Entity(id),v.clamp(0,CAP));}

pub fn has_tank(host:&mut dyn ServerHost,id:u32)->bool{
    let Ok(data)=maid_inventory::storage(host,id) else {return false};
    maid_inventory::peek(&data,maid_inventory::PACK_INDEX).is_some_and(|s|s.item().id(host)=="touhou_little_maid:tank_backpack")
}

/// 泡在水里补水。
pub fn tick(host:&mut dyn ServerHost,level:LevelRef,e:EntityRef){
    let id=e.id();
    if !has_tank(host,id){return}
    let Some(pos)=e.position(host) else {return};
    let block=[pos[0].floor() as i32,pos[1].floor() as i32,pos[2].floor() as i32];
    let in_water=level.block(host,block).is_some_and(|b|b.id(host)=="minecraft:water");
    let cur=water(host,id);
    if in_water && cur<CAP {put(host,id,(cur+REFILL).min(CAP));}
}

/// 灭火：水箱有水就消耗 100 mB 熄一处火。
pub fn extinguish(host:&mut dyn ServerHost,level:LevelRef,e:EntityRef,pos:[i32;3])->bool{
    let id=e.id();
    if !has_tank(host,id) {return false}
    if water(host,id)<USE_COST {return false}
    if !level.destroy_block(host,pos,false,None,false).is_ok_and(|r|r.is_some()){return false}
    let left=water(host,id)-USE_COST;
    put(host,id,left);
    true
}

// Only an actual vanilla water bucket or empty bucket is convertible.
// Preserve legacy water amounts, reject invalid or overfull stored values.
pub(crate) fn bucket_plan(water:i32,fill:bool)->Option<i32>{
 if !(0..=CAP).contains(&water){return None}
 let next=if fill{water.checked_add(BUCKET)?}else{water.checked_sub(BUCKET)?};
 (0..=CAP).contains(&next).then_some(next)
}

#[test]fn source_capacity_and_bucket_boundary(){
 assert_eq!(CAP,10*BUCKET);
 assert_eq!(bucket_plan(4000,true),Some(5000));
 assert_eq!(bucket_plan(9000,true),Some(10000));
 assert_eq!(bucket_plan(9001,true),None);
 assert_eq!(bucket_plan(10000,true),None);
 assert_eq!(bucket_plan(999,false),None);
 assert_eq!(bucket_plan(1000,false),Some(0));
 assert_eq!(bucket_plan(10000,false),Some(9000));
 assert_eq!(bucket_plan(-1,true),None);
 assert_eq!(bucket_plan(10001,false),None);
 let mut a=Attachments::default();let holder=Holder::Entity(1);
 WATER.set(&mut a,holder,4000).unwrap();
 let mut a=Attachments::from_nbt(a.to_nbt());
 assert_eq!(WATER.get_existing(&mut a,holder).unwrap(),Some(4000));
}
