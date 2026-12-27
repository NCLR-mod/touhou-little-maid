//! 水箱背包：装水量存在实体附件里（mB，上限 4000）。
//! 泡在水里每 10 tick 补 250 mB；灭火模式每次消耗 100 mB。
use mod_api::*;
use super::maid_inventory;

pub const CAP:i32=4000;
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

pub fn water(host:&mut dyn ServerHost,id:u32)->i32{
    WATER.get_existing(host,Holder::Entity(id)).ok().flatten().unwrap_or(0).clamp(0,CAP)
}
fn put(host:&mut dyn ServerHost,id:u32,v:i32){let _=WATER.set(host,Holder::Entity(id),v.clamp(0,CAP));}

pub fn has_tank(host:&mut dyn ServerHost,id:u32)->bool{
    let Ok(data)=maid_inventory::storage(host,id) else {return false};
    maid_inventory::peek(&data,maid_inventory::PACK_INDEX).is_some_and(|s|s.item().id(host).ends_with(":tank_backpack"))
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
