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

// Persist real fuel duration and a normalized input/output identity. Legacy
// saves retain burn time and contents; unidentified partial progress is reset.
static MARKER:AttachmentType<Compound>=AttachmentType{
    namespace:"touhou_little_maid",name:"oven_recipe",default:Compound::new,copy_on_death:false,
    codec:Some(AttachmentCodec{encode:|v|Ok(v.clone()),decode:|v|Ok(v.clone())}),sync:false,
};
static DURATION:AttachmentType<i32>=AttachmentType{
    namespace:"touhou_little_maid",name:"oven_burn_duration",default:||0,copy_on_death:false,
    codec:Some(AttachmentCodec{encode:codec_encode,decode:codec_decode}),sync:false,
};
/// Original setItem resets cook progress immediately when the input identity
/// changes, but moving more of the same item does not discard progress.
// Called inside the same server transaction as device exchange and item returns.
pub(crate) fn reset_device<S:AttachmentStore+?Sized>(h:&mut S,id:u32)->Result<(),AttachmentError>{
 let holder=Holder::Entity(id);
 for t in [&PROGRESS,&BURN,&DURATION]{
  t.get_existing(h,holder)?;t.set(h,holder,0)?;
  if t.get_existing(h,holder)?!=Some(0){return Err(AttachmentError::Decode)}
 }
 MARKER.get_existing(h,holder)?;MARKER.set(h,holder,Compound::new())?;
 if MARKER.get_existing(h,holder)?!=Some(Compound::new()){return Err(AttachmentError::Decode)}
 Ok(())
}
pub fn input_changed(h:&mut dyn ServerHost,id:u32,old:Option<&ItemStack>,new:Option<&ItemStack>)->Result<(),AttachmentError>{
    let same=match (old,new){(None,None)=>true,(Some(a),Some(b))=>ItemResource::of(a).matches(b),_=>false};
    if !same{
        let holder=Holder::Entity(id);
        PROGRESS.set(h,holder,0)?;
        MARKER.set(h,holder,Compound::new())?;
    }
    Ok(())
}
fn get(h:&mut dyn ServerHost,id:u32,t:&AttachmentType<i32>)->Option<i32>{
    Some(t.get_existing(h,Holder::Entity(id)).ok()?.unwrap_or(0).max(0))
}
fn has_oven(h:&dyn Host,data:&StackList<ItemResource>)->bool{
    peek(data,maid_inventory::PACK_INDEX).is_some_and(|s|s.item().id(h)=="touhou_little_maid:furnace_backpack")
}
pub fn fuel_capacity(h:&dyn Host,s:&ItemStack)->u32{
    if s.item().id(h)=="minecraft:bucket"{return 1}
    if h.item_burn_time(s.item()).unwrap_or(0)>0 {if h.item_crafting_remainder(s).is_some(){1}else{64}}else{0}
}
fn stack_limit(h:&dyn Host,s:&ItemStack)->u32{
    match ItemResource::of(s).value(h,&ComponentId::new("minecraft:max_stack_size").unwrap()){
        Some(Tag::Int(n))=>n.clamp(1,64) as u32,
        _=>h.max_stack_size(s.item()).unwrap_or(64).clamp(1,64)
    }
}
fn set_cell(data:&mut StackList<ItemResource>,i:usize,s:Option<ItemStack>){
    if data.len()<=i{data.resize(i+1,None)}
    data[i]=s.map(|s|(ItemResource::of(&s),s.count()));
}
fn one_less(s:&ItemStack)->Option<Option<ItemStack>>{
    match s.count(){0=>None,1=>Some(None),n=>{let mut next=s.clone();next.set_count(n-1).ok()?;Some(Some(next))}}
}
fn plain(h:&dyn Host,name:&str)->Option<ItemStack>{Some(ItemStack::of(h.item_key(&Identifier::parse_namespaced(name)?)?))}
fn fuel_next(h:&dyn Host,f:&ItemStack)->Option<Option<ItemStack>>{
    // Host metadata returns the actual data-remainder stack; do not erase
    // other remaining fuel items or fabricate a bucket when metadata fails.
    if let Some(r)=h.item_crafting_remainder(f){
        if f.count()!=1 || r.count()==0 || r.count()>stack_limit(h,&r){return None}
        return Some(Some(r))
    }
    if f.item().id(h)=="minecraft:lava_bucket"{return None}
    one_less(f)
}

fn temp_match(host:&dyn Host,level:LevelRef,input:&ItemStack)->Option<RecipeMatch>{
    level.recipe_for(host,&Identifier::parse_namespaced("minecraft:smelting")?,&RecipeInput::Single(input.clone())).ok().flatten()
}
fn recipe_marker(h:&dyn Host,input:&ItemStack,m:&RecipeMatch)->Option<Compound>{
    let mut one=input.clone();one.set_count(1).ok()?;
    Some([("input".into(),Tag::Compound(one.to_nbt(h)?)),("recipe".into(),Tag::String(m.recipe.to_string().as_str().into())),("result".into(),Tag::Compound(m.output.to_nbt(h)?)),("time".into(),Tag::Int(m.processing_time.max(1).min(i32::MAX as _) as i32))].into())
}
fn output_after(h:&dyn Host,data:&StackList<ItemResource>,m:&RecipeMatch)->Option<ItemStack>{
    let mut o=m.output.clone();
    let n=if let Some(out)=peek(data,OUT){
        if !ItemResource::of(&out).matches(&o){return None}
        out.count().checked_add(o.count())?
    }else{o.count()};
    if n==0||n>stack_limit(h,&o){return None}
    o.set_count(n).ok()?;Some(o)
}
// The source credits floor(rate) plus a Bernoulli sample of its fraction.
// Deterministic world-tick/entity/cook ordinal prevents retrying a failed
// transaction from rerolling the award. No device/client RNG is involved.
fn recipe_xp(rate:f32,seed:u64)->i32{
    if !rate.is_finite()||rate<=0.{return 0}
    let r=rate.min(super::maid_experience_plan::XP_LIMIT as f32);
    let mut z=seed.wrapping_add(0x9e3779b97f4a7c15);
    z=(z^(z>>30)).wrapping_mul(0xbf58476d1ce4e5b9);
    z=(z^(z>>27)).wrapping_mul(0x94d049bb133111eb);
    z^=z>>31;
    let sample=(z>>40) as f32/16_777_216.;
    r.floor() as i32+i32::from(sample<r.fract())
}
fn cook_progress(burn:i32,ready:bool,has_input_fuel:bool,progress:i32,total:i32)->i32{
    if burn>0&&ready {progress.saturating_add(1).min(total)}
    else if burn>0||has_input_fuel {0}
    else {progress.saturating_sub(2).clamp(0,total)}
}
/// Simulate the original single-tick furnace state machine in a bounded batch.
/// The burn clock continues even if input/output prevents cooking.
pub fn tick(h:&mut dyn ServerHost,level:LevelRef,id:u32,dt:i32)->bool{
    let holder=Holder::Entity(id);
    let Ok(before)=maid_inventory::storage(h,id)else{return false};
    if !has_oven(h,&before){return false}
    let (Some(old_p),Some(old_b),Some(old_d),Ok(old_m))=(get(h,id,&PROGRESS),get(h,id,&BURN),get(h,id,&DURATION),MARKER.get_existing(h,holder))else{return false};
    let old_m=old_m.unwrap_or_default();
    let mut data=before.clone();
    let (mut p,mut b,mut d,mut marker)=(old_p,old_b,old_d.max(old_b),old_m.clone());
    let Ok(old_xp)=maid_inventory::MAID_XP.get_existing(h,holder)else{return false};
    let mut xp=old_xp.unwrap_or(0);
    let now=level.game_time(h).unwrap_or(0) as u64;
    // Resolve actual recipe once per input change, not ten host lookups.
    let mut previous_input:Option<ItemStack>=None;
    let mut recipe:Option<RecipeMatch>=None;
    for step in 0..dt.clamp(0,10){
        b=b.saturating_sub(1).max(0);
        let input=peek(&data,INPUT);
        if step==0||input!=previous_input{
            recipe=input.as_ref().and_then(|i|temp_match(h,level,i));
            let next_marker=input.as_ref().zip(recipe.as_ref()).and_then(|(i,m)|recipe_marker(h,i,m)).unwrap_or_default();
            if next_marker!=marker{p=0;marker=next_marker;}
            previous_input=input.clone();
        }
        let total=recipe.as_ref().map_or(200,|m|m.processing_time.max(1).min(i32::MAX as _) as i32);
        let output=recipe.as_ref().and_then(|m|output_after(h,&data,m));
        let ready=output.is_some()&&!marker.is_empty();
        let fuel=peek(&data,FUEL);
        let has_input_fuel=input.is_some()&&fuel.is_some();
        if b==0 && ready && has_input_fuel {
            if let Some(f)=fuel.as_ref(){
                let dur=h.item_burn_time(f.item()).unwrap_or(0);
                if dur>0{if let Some(left)=fuel_next(h,f){set_cell(&mut data,FUEL,left);b=dur;d=dur;}}
            }
        }
        p=cook_progress(b,ready,has_input_fuel,p,total);
        if p==total&&ready {
            let Some(i)=input.as_ref()else{return false};
            let Some(left)=one_less(i)else{return false};
            if i.item().id(h)=="minecraft:wet_sponge" {
                if let (Some(bucket),Some(f))=(plain(h,"minecraft:bucket"),peek(&data,FUEL)){
                    if f.count()==1&&ItemResource::of(&bucket).matches(&f){
                        let Some(water)=plain(h,"minecraft:water_bucket")else{return false};
                        set_cell(&mut data,FUEL,Some(water));
                    }
                }
            }
            set_cell(&mut data,INPUT,left);set_cell(&mut data,OUT,output);p=0;
            if let Some(m)=recipe.as_ref(){
                let seed=now.rotate_left(21)^(id as u64).wrapping_mul(0x9e3779b97f4a7c15)^step as u64;
                xp=xp.saturating_add(recipe_xp(m.experience,seed)).min(super::maid_experience_plan::XP_LIMIT);
            }
        }
    }
    let changed=!maid_inventory::storage_unchanged(&before,&data);
    if !changed&&(p,b,d,&marker)==(old_p,old_b,old_d,&old_m){return false}
    h.transaction(|h,_|{
        if !maid_inventory::storage_unchanged(&maid_inventory::storage(h,id).map_err(|_|())?,&before)
            ||get(h,id,&PROGRESS)!=Some(old_p)||get(h,id,&BURN)!=Some(old_b)||get(h,id,&DURATION)!=Some(old_d)
            ||MARKER.get_existing(h,holder).map_err(|_|())?.unwrap_or_default()!=old_m
            ||maid_inventory::MAID_XP.get_existing(h,holder).map_err(|_|())?!=old_xp{return Err(())}
        if changed{maid_inventory::BAG.set(h,holder,data).map_err(|_|())?;}
        PROGRESS.set(h,holder,p).map_err(|_|())?;BURN.set(h,holder,b).map_err(|_|())?;
        DURATION.set(h,holder,d).map_err(|_|())?;MARKER.set(h,holder,marker).map_err(|_|())?;
        if xp!=old_xp.unwrap_or(0){maid_inventory::MAID_XP.set(h,holder,xp).map_err(|_|())?;}
        Ok::<(),()>(())
    }).is_ok()
}
pub fn status(h:&mut dyn ServerHost,id:u32,level:Option<LevelRef>)->(i32,i32){
    let p=get(h,id,&PROGRESS).unwrap_or(0);
    let b=get(h,id,&BURN).unwrap_or(0);let d=get(h,id,&DURATION).unwrap_or(0).max(b).max(1);
    let total=level.and_then(|lv|{let data=maid_inventory::storage(h,id).ok()?;let i=peek(&data,INPUT)?;temp_match(h,lv,&i).map(|m|m.processing_time.max(1).min(i32::MAX as _) as i32)}).unwrap_or(200);
    (((p as i64*1000)/(total as i64)).clamp(0,1000) as i32,((b as i64*1000)/(d as i64)).clamp(0,1000) as i32)
}
#[test]fn original_furnace_progress(){
    assert_eq!(cook_progress(1,true,true,199,200),200);
    assert_eq!(cook_progress(1,false,false,199,200),0);
    assert_eq!(cook_progress(0,true,false,199,200),197);
    assert_eq!(cook_progress(0,true,true,199,200),0);
}

#[test]fn recipe_experience_floor_and_fraction(){
    assert_eq!(recipe_xp(0.,1),0);assert_eq!(recipe_xp(f32::NAN,1),0);
    assert_eq!(recipe_xp(2.,1),2);
    let samples:Vec<_>=(0..1000).map(|seed|recipe_xp(0.25,seed)).collect();
    let total:i32=samples.iter().sum();assert!((185..=315).contains(&total));
    assert!(samples.iter().all(|v|*v==0||*v==1));
}

#[test]fn actual_output_matching_capacity_and_single_input(){
    use mod_api::prelude::ItemsHost;
    let mut h=mod_api::testing::FakeHost::new();
    let ids=["minecraft:stone","minecraft:iron_ingot"].map(|s|Identifier::parse_namespaced(s).unwrap());
    h.registries.resolve_items(ids.clone()).unwrap();
    let [mut stone,iron]=ids.map(|i|ItemStack::of(h.item_key(&i).unwrap()));
    let recipe=RecipeMatch::new(Identifier::parse_namespaced("minecraft:test_smelting").unwrap(),iron.clone(),vec![],0.25,200);
    let mut data=vec![];
    assert_eq!(output_after(&h,&data,&recipe),Some(iron.clone()));
    set_cell(&mut data,OUT,Some(stone.clone()));
    assert!(output_after(&h,&data,&recipe).is_none());
    let mut full=iron.clone();full.set_count(64).unwrap();set_cell(&mut data,OUT,Some(full));
    assert!(output_after(&h,&data,&recipe).is_none());
    let mut almost=iron.clone();almost.set_count(63).unwrap();set_cell(&mut data,OUT,Some(almost));
    assert_eq!(output_after(&h,&data,&recipe).unwrap().count(),64);
    stone.set_count(3).unwrap();let remaining=one_less(&stone).unwrap().unwrap();
    assert_eq!(remaining.count(),2);assert!(ItemResource::of(&remaining).matches(&stone));
}

#[test]fn input_identity_change_resets_only_progress(){
    use mod_api::prelude::{ItemsHost,EntitiesHost};
    let mut h=mod_api::testing::FakeHost::new();
    let ids=["minecraft:stone","minecraft:iron_ingot"].map(|s|Identifier::parse_namespaced(s).unwrap());
    h.registries.resolve_items(ids.clone()).unwrap();
    let [stone,iron]=ids.map(|i|ItemStack::of(h.item_key(&i).unwrap()));
    h.level.entity(20,"minecraft:wandering_trader");
    let holder=Holder::Entity(20);
    PROGRESS.set(&mut h.attachments,holder,17).unwrap();
    BURN.set(&mut h.attachments,holder,85).unwrap();
    let mut more=stone.clone();more.set_count(2).unwrap();
    input_changed(&mut h,20,Some(&stone),Some(&more)).unwrap();
    assert_eq!(get(&mut h,20,&PROGRESS),Some(17));
    input_changed(&mut h,20,Some(&stone),Some(&iron)).unwrap();
    assert_eq!(get(&mut h,20,&PROGRESS),Some(0));
    assert_eq!(get(&mut h,20,&BURN),Some(85));
}
#[test]fn device_exchange_resets_real_furnace_clocks_and_marker_only(){
 let mut h=Attachments::default();let holder=Holder::Entity(9);
 PROGRESS.set(&mut h,holder,17).unwrap();BURN.set(&mut h,holder,80).unwrap();DURATION.set(&mut h,holder,160).unwrap();
 MARKER.set(&mut h,holder,[("test".into(),Tag::Int(1))].into()).unwrap();
 reset_device(&mut h,9).unwrap();
 for t in [&PROGRESS,&BURN,&DURATION]{assert_eq!(t.get_existing(&mut h,holder).unwrap(),Some(0))}
 assert_eq!(MARKER.get_existing(&mut h,holder).unwrap(),Some(Compound::new()));
}
