//! 熔炉背包：输入/燃料/产出三个槽走引擎的熔炼配方匹配（smelting/blasting 统一按 smelting），
//! 烧炼进度与剩余燃烧时间存在实体附件里，每 10 tick 推进一步。
use mod_api::*;
use super::maid_inventory::{self,peek};

pub const INPUT:usize=210;
pub const FUEL:usize=211;
pub const OUT:usize=212;

fn codec_encode(v:&i32)->Result<Compound,AttachmentError>{
    let c:Compound=[("v".into(),Tag::Int(*v))].into();
    Ok(c)
}
fn codec_decode(c:&Compound)->Result<i32,AttachmentError>{
    match c.values().next(){Some(Tag::Int(v))=>Ok(*v),Some(Tag::Byte(v))=>Ok(*v as i32),Some(Tag::Short(v))=>Ok(*v as i32),_=>Err(AttachmentError::Decode)}
}
pub static PROGRESS:AttachmentType<i32>=AttachmentType{
    namespace:"touhou_little_maid",name:"oven_progress",default:||0,copy_on_death:false,
    codec:Some(AttachmentCodec{encode:codec_encode,decode:codec_decode}),sync:false,
};
pub static BURN:AttachmentType<i32>=AttachmentType{
    namespace:"touhou_little_maid",name:"oven_burn",default:||0,copy_on_death:false,
    codec:Some(AttachmentCodec{encode:codec_encode,decode:codec_decode}),sync:false,
};

fn get(host:&mut dyn ServerHost,id:u32,t:&AttachmentType<i32>)->i32{
    t.get_existing(host,Holder::Entity(id)).ok().flatten().unwrap_or(0)
}
fn set(host:&mut dyn ServerHost,id:u32,t:&AttachmentType<i32>,v:i32){
    let _=t.set(host,Holder::Entity(id),v.max(0));
}

fn has_oven(host:&mut dyn ServerHost,id:u32)->bool{
    let Ok(data)=maid_inventory::storage(host,id) else {return false};
    peek(&data,maid_inventory::PACK_INDEX).is_some_and(|s|{
        let name=s.item().id(host);
        name.ends_with(":furnace_backpack")
    })
}

/// 推进一次烧炼（dt 为距上次的 tick 数）。
pub fn tick(host:&mut dyn ServerHost,level:LevelRef,id:u32,dt:i32){
    if !has_oven(host,id){return}
    let Ok(mut data)=maid_inventory::storage(host,id) else {return};
    let Some(input)=peek(&data,INPUT) else {set(host,id,&PROGRESS,0);return};
    let Some(m)=temp_match(host,level,&input) else {set(host,id,&PROGRESS,0);return};
    let out=peek(&data,OUT);
    let fits=match &out {
        None=>true,
        Some(s)=>ItemResource::of(s).matches(&m.output)&&s.count()+m.output.count()<=64,
    };
    if !fits {set(host,id,&PROGRESS,0);return}
    let mut progress=get(host,id,&PROGRESS);
    let mut burn=get(host,id,&BURN);
    let time=m.processing_time.max(1) as i32;
    if burn<=0 {
        if let Some(fuel)=peek(&data,FUEL) {
            let t=host.item_burn_time(fuel.item()).unwrap_or(0);
            if t>0 {
                let n=fuel.count();
                if n>1 {data[FUEL]=Some((ItemResource::of(&fuel),n-1));}else{data[FUEL]=None;}
                burn=t;
            }
        }
    }
    if burn>0 {
        burn=(burn-dt).max(0);
        progress+=dt;
        if progress>=time {
            progress=0;
            let n=input.count();
            if n>1 {data[INPUT]=Some((ItemResource::of(&input),n-1));}else{data[INPUT]=None;}
            let total=out.as_ref().map_or(m.output.count(),|s|s.count()+m.output.count());
            let mut o=m.output.clone();
            let _=o.set_count(total);
            data[OUT]=Some((ItemResource::of(&o),total));
        }
    } else {
        progress=0;
    }
    let _=maid_inventory::BAG.set(host,Holder::Entity(id),data);
    set(host,id,&PROGRESS,progress);
    set(host,id,&BURN,burn);
}

fn temp_match(host:&mut dyn ServerHost,level:LevelRef,input:&ItemStack)->Option<RecipeMatch>{
    let raw:&dyn Host=&*host;
    let kind=Identifier::parse_namespaced("minecraft:smelting")?;
    level.recipe_for(raw,&kind,&RecipeInput::Single(input.clone())).ok().flatten()
}

/// 客户端显示用的进度：0..=1000 千分比。
pub fn status(host:&mut dyn ServerHost,id:u32,level:Option<LevelRef>)->(i32,i32){
    let p=get(host,id,&PROGRESS);
    let b=get(host,id,&BURN);
    let total=level.and_then(|level|{
        let data=maid_inventory::storage(host,id).ok()?;
        let input=peek(&data,INPUT)?;
        temp_match(host,level,&input).map(|m|m.processing_time.max(1) as i32)
    }).unwrap_or(200);
    let percent=if total>0 {(p*1000/total).clamp(0,1000)}else{0};
    let flame=if b>0 {(b*1000/200).clamp(0,1000)}else{0};
    (percent,flame)
}
