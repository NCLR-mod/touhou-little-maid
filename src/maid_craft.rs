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

// Clear returns each real ingredient to the same maid storage. If the bag
// cannot hold every stack, leave the entire grid unchanged.
fn clear_plan(host:&dyn Host,data:&StackList<ItemResource>)->Option<StackList<ItemResource>>{
    let mut next=data.clone();
    let cap=maid_inventory::local_capacity(host,data);
    for i in GRID..OUT{
        if let Some(s)=peek(data,i){
            if !maid_inventory::insert_craft_stack(host,&mut next,cap,&s){return None}
            next[i]=None;
        }
    }
    if let Some(slot)=next.get_mut(OUT){*slot=None}
    Some(next)
}
pub fn clear(host:&mut dyn ServerHost,id:u32)->bool{
    let Ok(data)=maid_inventory::storage(host,id)else{return false};
    let Some(next)=clear_plan(host,&data)else{return false};
    maid_inventory::BAG.set(host,Holder::Entity(id),next).is_ok()
}

// Result is calculated from the current recipe, not saved as owned inventory.
// Consume and return recipe remainders in a copy. Refuse the entire craft
// when the output or a remainder cannot fit; never destroy ingredients.
fn craft_plan(host:&dyn Host,data:&StackList<ItemResource>,out:&ItemStack,remainders:&[Option<ItemStack>])->Option<StackList<ItemResource>>{
    let cap=maid_inventory::local_capacity(host,data);
    let mut next=data.clone();
    for i in 0..9{
        if let Some(s)=peek(data,GRID+i){
            let n=s.count();
            next[GRID+i]=if n>1{Some((ItemResource::of(&s),n-1))}else{None};
        }
    }
    for (i,r) in remainders.iter().take(9).enumerate(){
        let Some(r)=r else{continue};
        if next.len()<=GRID+i{next.resize(GRID+i+1,None)}
        if next[GRID+i].is_none(){
            next[GRID+i]=Some((ItemResource::of(r),r.count()));
        }else if !maid_inventory::insert_craft_stack(host,&mut next,cap,r){return None}
    }
    if !maid_inventory::insert_craft_stack(host,&mut next,cap,out){return None}
    if let Some(slot)=next.get_mut(OUT){*slot=None}
    Some(next)
}
pub fn take(host:&mut dyn ServerHost,level:LevelRef,id:u32)->Result<ItemStack,()>{
    let data=maid_inventory::storage(host,id).map_err(|_|())?;
    let found=matched(host,level,&data).ok_or(())?;
    let next=craft_plan(host,&data,&found.output,&found.remainders).ok_or(())?;
    maid_inventory::BAG.set(host,Holder::Entity(id),next).map_err(|_|())?;
    Ok(found.output)
}

#[cfg(test)]
mod tests{
 use super::*;
 use mod_api::prelude::ItemsHost;
 fn fixture()->(mod_api::testing::FakeHost,ItemStack,ItemStack){
  let mut h=mod_api::testing::FakeHost::new();
  let ids=["minecraft:stone","minecraft:bucket"].map(|s|Identifier::parse_namespaced(s).unwrap());
  h.registries.resolve_items(ids.clone()).unwrap();
  let [stone,bucket]=ids.map(|i|ItemStack::of(h.item_key(&i).unwrap()));
  (h,stone,bucket)
 }
 #[test]fn clear_preserves_all_real_ingredients_and_refuses_full_bag(){
  let (h,stone,bucket)=fixture();
  let mut d=vec![None;OUT+1];
  d[GRID]=Some((ItemResource::of(&stone),5));
  d[GRID+2]=Some((ItemResource::of(&bucket),1));
  d[OUT]=Some((ItemResource::of(&stone),1)); // old preview
  let n=clear_plan(&h,&d).unwrap();
  assert_eq!(peek(&n,0).unwrap().count(),5);assert_eq!(peek(&n,1).unwrap().item(),bucket.item());
  assert!(n[GRID..=OUT].iter().all(Option::is_none));
  for i in 0..9{d[i]=Some((ItemResource::of(&stone),64));}
  assert!(clear_plan(&h,&d).is_none());
  assert_eq!(peek(&d,GRID).unwrap().count(),5);assert!(peek(&d,GRID+2).is_some());
 }
 #[test]fn craft_preserves_remainders_and_refuses_full_bag(){
  let (h,stone,bucket)=fixture();let mut d=vec![None;OUT+1];
  d[GRID]=Some((ItemResource::of(&stone),2));d[OUT]=Some((ItemResource::of(&stone),1));
  let n=craft_plan(&h,&d,&stone,&[Some(bucket.clone())]).unwrap();
  assert_eq!(peek(&n,GRID).unwrap().count(),1);
  assert_eq!(peek(&n,0).unwrap().item(),bucket.item());
  assert_eq!(peek(&n,1).unwrap().item(),stone.item());
  assert!(peek(&n,OUT).is_none());
  for i in 0..9{d[i]=Some((ItemResource::of(&stone),64));}
  assert!(craft_plan(&h,&d,&stone,&[Some(bucket)]).is_none());
  assert_eq!(peek(&d,GRID).unwrap().count(),2);
 }
 #[test]fn legacy_preview_is_not_owned_inventory(){
  let (h,stone,_)=fixture();let mut d=vec![None;OUT+1];
  d[GRID]=Some((ItemResource::of(&stone),2));d[OUT]=Some((ItemResource::of(&stone),1));
  let n=maid_inventory::decode_bag(&h,&maid_inventory::encode_bag(&h,&d).unwrap()).unwrap();
  assert_eq!(peek(&n,GRID).unwrap().count(),2);assert!(peek(&n,OUT).is_none());
 }
}
