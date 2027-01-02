//! Owner-protected original tombstone mechanic: capture the finalized death
//! drop list exactly once, persist all actual stacks and release atomically.
use mod_api::*;
pub const KIND:&str="touhou_little_maid:tombstone";
const MODEL:&str="touhou_little_maid:fairy/tombstone";
static MESH:std::sync::Mutex<Option<ModelRef>>=std::sync::Mutex::new(None);
pub fn models()->Vec<String>{vec![MODEL.to_owned()]}
pub fn refresh(h:&dyn ClientHost){
 let Some(id)=Identifier::parse_namespaced(MODEL)else{return};
 if let Ok(m)=h.render_assets().model(&id){*MESH.lock().unwrap_or_else(|e|e.into_inner())=Some(m);}
}
pub struct Renderer;
impl EntityRenderer for Renderer{fn submit(&self,e:&EntityRenderState,d:&mut dyn BlockEntityDrawContext)->Result<(),String>{
 let Some(m)=*MESH.lock().unwrap_or_else(|e|e.into_inner())else{return Err("tombstone model not ready".into())};
 d.push();d.rotate_about([0.,1.,0.],-e.yaw,[0.;3]);let r=d.model(m,0xffffffff);d.pop();r.map_err(|err|format!("{err:?}"))
}}
pub fn join(h:&mut dyn ServerHost,e:EntityRef){
 if let Some(m)=h.mob(e){let _=m.set_no_ai(h,true);let _=m.set_persistence_required(h);let _=m.set_can_pick_up_loot(h,false);}
 let _=e.set_invulnerable(h,true);
}
pub fn capture(h:&mut dyn ServerHost,dead:u32,drops:&mut Vec<ItemDrop>){
 let Some(e)=h.entity(dead)else{return};
 let maid_uuid=e.uuid(h);let stable=super::fox_scroll::maid_key(h,e);
 super::fox_scroll::forget_maid(h,maid_uuid,stable);
 let dead_name=e.name(h);
 let Some(owner)=super::owner_id(h,dead)else{super::maid_inventory::drop_storage(h,dead,drops,true);return};
 let (Some(pos),Some(level))=(e.position(h),e.level(h))else{return};
 // Native engine has already cleared the equipment slots that actually
 // rolled to drop. Recover any remaining gear from older saved maids only
 // after confirming the equipment slot was cleared, avoiding duplicates.
 if let Some(l)=h.living(e){
  for slot in super::maid_inventory::EQ{
   if let Some(stack)=l.equipment(h,slot){
    if l.set_equipment(h,slot,None)==Ok(true){drops.push(ItemDrop::new(stack,pos,[0.,0.1,0.],10));}
   }
  }
 }
 super::maid_inventory::drop_storage(h,dead,drops,true);
 if let Some(film)=super::maid_film::make(h,e){drops.push(ItemDrop::new(film,pos,[0.,0.1,0.],10));}
 if drops.is_empty(){return}
 // Retain protection even if world spawning is unavailable.
 for item in drops.iter_mut(){item.target=Some(owner);item.age=ItemDrop::UNLIMITED_LIFETIME;}
 let data:StackList<ItemResource>=drops.iter().filter(|d|d.stack.count()>0).map(|d|Some((ItemResource::of(&d.stack),d.stack.count()))).collect();
 if data.is_empty(){return}
 let Some(grave)=level.spawn_mob(h,KIND,pos,SpawnReason::MobSummoned)else{return};
 let holder=Holder::Entity(grave.id());
 // Only transfer ownership once both attachments save successfully. If
 // any store fails, discard the empty grave and leave original drops intact.
 let ok=super::OWNER.set(h,holder,format!("{owner:032x}")).is_ok()&&super::maid_inventory::BAG.set(h,holder,data).is_ok();
 if ok{join(h,grave);super::fox_scroll::observe(h,grave,super::fox_scroll::Kind::Grave,dead_name.as_deref());drops.clear();}
 else{let _=grave.discard(h);}
}
pub fn interact(h:&mut dyn ServerHost,e:EntityRef,p:PlayerRef,hand:Hand)->bool{
 if hand!=Hand::Main||p.is_spectator(h)!=Some(false)||p.is_fake(h)!=Some(false){return true}
 let holder=Holder::Entity(e.id());
 if super::owner_id(h,e.id())!=Some(p.uuid()){
  let _=p.action_bar(h,Text::literal("这不是你的女仆墓碑。"));return true
 }
 let Ok(data)=super::maid_inventory::storage(h,e.id())else{return true};
 let held:Vec<_>=data.iter().flatten().filter_map(|(r,n)|r.to_stack(*n)).collect();
 let grave_uuid=e.uuid(h);
 if held.is_empty(){if e.discard(h){super::fox_scroll::forget(h,super::fox_scroll::Kind::Grave,grave_uuid);}return true}
 // Original normal interaction is all-or-nothing. Sneak retrieves as
 // many whole stacks as fit, leaving overflow secured instead of dropping
 // it where someone else can steal it.
 let sneak=p.entity().is_shift_key_down(h)==Some(true);
 if !sneak{
  let ok=h.transaction(|h,tx|{for stack in &held{super::give::give(h,tx,p.uuid(),stack)?;}super::maid_inventory::BAG.set(h,holder,Vec::new()).map_err(|_|())}).is_ok();
  if ok{if e.discard(h){super::fox_scroll::forget(h,super::fox_scroll::Kind::Grave,grave_uuid);}let _=p.action_bar(h,Text::literal("已取回女仆墓碑中的物品。"));}
  else{let _=p.action_bar(h,Text::literal("背包空间不足；潜行右键可以分批取回。"));}
  return true
 }
 let mut items=data;let mut recovered=0usize;
 for i in 0..items.len(){
  let Some(stack)=items[i].as_ref().and_then(|(r,n)|r.to_stack(*n))else{continue};
  let mut next=items.clone();next[i]=None;
  if h.transaction(|h,tx|{super::give::give(h,tx,p.uuid(),&stack)?;super::maid_inventory::BAG.set(h,holder,next.clone()).map_err(|_|())}).is_ok(){items=next;recovered+=1;}
 }
 let remain=items.iter().filter(|x|x.is_some()).count();
 if remain==0{if e.discard(h){super::fox_scroll::forget(h,super::fox_scroll::Kind::Grave,grave_uuid);}}
 let _=p.action_bar(h,Text::literal(format!("取回 {recovered} 组，剩余 {remain} 组。")));true
}

pub fn fallback_drops(h:&mut dyn ServerHost,id:u32,drops:&mut Vec<ItemDrop>){
 let owner=super::owner_id(h,id);let n=drops.len();
 super::maid_inventory::drop_storage(h,id,drops,false);
 for d in &mut drops[n..]{d.target=owner;d.age=ItemDrop::UNLIMITED_LIFETIME;}
}
