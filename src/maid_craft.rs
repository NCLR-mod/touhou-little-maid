//! 工作台背包：3×3 合成走引擎的配方匹配器（支持数据包配方）。
//! 合成格与结果槽保存在女仆存储的 200..209 索引处，结果槽只展示，
//! 点一下结果才消耗一份材料并把产物放进背包。
use mod_api::*;
use super::maid_inventory::{self,peek};

pub const GRID:usize=200;
pub const OUT:usize=209;
const SIZE:u32=3;

pub fn slot_at(i:usize)->usize{GRID+i}

pub fn matched(host:&mut dyn ServerHost,level:LevelRef,data:&StackList<ItemResource>)->Option<RecipeMatch>{
    let host:&dyn Host=&*host;
    let empty=(0..9).all(|i|peek(data,GRID+i).is_none());
    if empty {return None}
    let slots:Vec<Option<ItemStack>>=(0..9).map(|i|peek(data,GRID+i)).collect();
    let input=RecipeInput::Crafting{width:SIZE,height:SIZE,slots};
    let kind=Identifier::parse_namespaced("minecraft:crafting")?;
    level.recipe_for(host,&kind,&input).ok().flatten()
}

/// 结果槽刷新。材料变了就重算；配方没了就清空。
pub fn refresh(host:&mut dyn ServerHost,level:LevelRef,data:&mut StackList<ItemResource>){
    let result=matched(host,level,data).map(|m|m.output);
    if data.len()<=OUT {data.resize(OUT+1,None);}
    data[OUT]=result.map(|s|(ItemResource::of(&s),s.count()));
}

pub fn clear(host:&mut dyn ServerHost,id:u32){
    if let Ok(mut data)=maid_inventory::storage(host,id){
        for i in 0..10 {
            if data.len()>GRID+i {data[GRID+i]=None;}
        }
        let _=maid_inventory::BAG.set(host,Holder::Entity(id),data);
    }
}

/// 取一次产物。背包放不下时什么都不消耗。
pub fn take(host:&mut dyn ServerHost,level:LevelRef,id:u32)->Result<ItemStack,()>{
    let Ok(mut data)=maid_inventory::storage(host,id) else {return Err(())};
    let Some(found)=matched(host,level,&data) else {return Err(())};
    let mut out=found.output.clone();
    let pack=peek(&data,maid_inventory::PACK_INDEX);
    let cap=maid_inventory::local_capacity(host,&data);
    if cap==0 {return Err(())}
    let mut target=None;
    for i in maid_inventory::bag_indices(cap) {
        if peek(&data,i).is_none(){target=Some((i,0u32));break}
    }
    if target.is_none() {
        for i in maid_inventory::bag_indices(cap) {
            if let Some(s)=peek(&data,i) {
                if ItemResource::of(&s).matches(&out) && s.count()+out.count()<=64 {target=Some((i,s.count()));break}
            }
        }
    }
    let Some((slot,existing))=target else {return Err(())};
    for i in 0..9 {
        if let Some(s)=peek(&data,GRID+i) {
            let n=s.count();
            data[GRID+i]=if n>1 {Some((ItemResource::of(&s),n-1))} else {None};
        }
    }
    // 桶之类留下的容器回填到刚空出来的格子，避免凭空多出来。
    for (i,r) in found.remainders.iter().enumerate() {
        if i>=9 {break}
        if let Some(r)=r {
            if data.len()<=GRID+i {data.resize(GRID+i+1,None);}
            if data[GRID+i].is_none() {data[GRID+i]=Some((ItemResource::of(r),r.count()));}
        }
    }
    let total=existing+out.count();
    let _=out.set_count(total);
    if data.len()<=slot {data.resize(slot+1,None);}
    data[slot]=Some((ItemResource::of(&out),total));
    maid_inventory::BAG.set(host,Holder::Entity(id),data).map_err(|_|())?;
    Ok(found.output)
}
