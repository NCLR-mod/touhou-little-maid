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
 // The original is a stationary general entity. The compatible living
 // body can use the real no-gravity flag; do not enable block noclip.
 let _=e.set_no_gravity(h,true);let _=e.set_velocity(h,[0.;3]);
}
pub(crate) fn vanishes_with_tag(stack:&ItemStack,protected:Option<bool>)->bool{
 protected==Some(false)&&stack.enchantments().iter().any(|(id,n)|id=="minecraft:vanishing_curse"&&*n>0)
}
pub(crate) fn has_unprotected_vanishing(h:&dyn Host,stack:&ItemStack)->bool{
 // Read the original merged item tag, not a guessed blacklist. Unknown
 // tag membership must never destroy an item.
 if !stack.enchantments().iter().any(|(id,n)|id=="minecraft:vanishing_curse"&&*n>0){return false}
 let tag=Identifier::parse_namespaced("touhou_little_maid:maid_vanishing_blocklist_item").and_then(|id|h.tags().key(&id));
 vanishes_with_tag(stack,tag.and_then(|t|h.tags().is_in_tag(stack.item(),t)))
}
fn original_grave_anchor(pos:[f64;3],min:i32,height:i32)->Option<([f64;3],bool)>{
 if !pos.iter().all(|v|v.is_finite())||pos[0].abs()>=30_000_000.||pos[2].abs()>=30_000_000.{return None}
 // Original lower min+5 and upper maxBuildHeight. The NCLR living
 // template needs its body below the exclusive native top, so cap at -2.
 let lower=min.checked_add(5)?;let upper=min.checked_add(height)?.checked_sub(2)?;
 if lower>upper{return None}
 let y=pos[1].floor();let clamped=y.clamp(f64::from(lower),f64::from(upper));
 Some(([pos[0].floor()+0.5,clamped,pos[2].floor()+0.5],y!=clamped))
}
fn emergency_grave_anchor(anchor:[f64;3],min:i32,height:i32,mut safe:impl FnMut([f64;3])->bool)->Option<[f64;3]>{
 let lower=f64::from(min.checked_add(5)?);let upper=f64::from(min.checked_add(height)?.checked_sub(2)?);
 for n in 0..=8{for dy in if n==0{[0,0]}else{[n,-n]}{for [dx,dz] in [[0,0],[1,0],[-1,0],[0,1],[0,-1]]{
  let p=[anchor[0]+f64::from(dx),anchor[1]+f64::from(dy),anchor[2]+f64::from(dz)];
  if p[1]>=lower&&p[1]<=upper&&p[0].abs()<30_000_000.&&p[2].abs()<30_000_000.&&safe(p){return Some(p)}
 }}}
 None
}
fn grave_destination(h:&dyn ServerHost,l:LevelRef,pos:[f64;3])->([f64;3],bool){
 let Some(ty)=l.dimension_type(h)else{return (pos,false)};
 let Some((anchor,clamped))=original_grave_anchor(pos,ty.min_y,ty.height)else{return (pos,false)};
 let loaded=|p:[f64;3]|{let a=p.map(|v|v.floor()as i32);l.is_loaded(h,a)&&l.is_loaded(h,[a[0],a[1].saturating_add(1),a[2]])};
 if !clamped{return if loaded(anchor){(anchor,false)}else{(pos,false)}}
 let candidate=emergency_grave_anchor(anchor,ty.min_y,ty.height,|p|loaded(p)&&l.has_collisions(h,[p[0]-0.4,p[1],p[2]-0.4,p[0]+0.4,p[1]+1.2,p[2]+0.4])==Some(false));
 // No unsafe teleport or forced chunk load. If no accessible cell can be
 // confirmed, retain the old fallback rather than claim a rescued grave.
 candidate.map_or((pos,false),|p|(p,true))
}
pub fn capture(h:&mut dyn ServerHost,dead:u32,drops:&mut Vec<ItemDrop>){
 let Some(e)=h.entity(dead)else{return};
 let maid_uuid=e.uuid(h);let stable=super::fox_scroll::maid_key(h,e);
 super::fox_scroll::forget_maid(h,maid_uuid,stable);
 let dead_name=e.name(h);
 let Some(owner)=super::owner_id(h,dead)else{super::maid_inventory::drop_storage(h,dead,drops,true,false);return};
 let (Some(pos),Some(level))=(e.position(h),e.level(h))else{return};
 let (grave_pos,emergency)=grave_destination(h,level,pos);
 let vanishing=matches!(level.game_rule(h,"minecraft:keep_inventory"),Ok(Some(GameRuleValue::Bool(false))));
 // Native engine has already cleared the equipment slots that actually
 // rolled to drop. Recover any remaining gear from older saved maids only
 // after confirming the equipment slot was cleared, avoiding duplicates.
 if let Some(l)=h.living(e){
  for slot in super::maid_inventory::EQ{
   if let Some(stack)=l.equipment(h,slot){
    let erase=vanishing&&has_unprotected_vanishing(h,&stack);
    if l.set_equipment(h,slot,None)==Ok(true)&&!erase{drops.push(ItemDrop::new(stack,pos,[0.,0.1,0.],10));}
   }
  }
 }
 super::maid_inventory::drop_storage(h,dead,drops,true,vanishing);
 if let Some(film)=super::maid_film::make(h,e){drops.push(ItemDrop::new(film,pos,[0.,0.1,0.],10));}
 if drops.is_empty(){return}
 // Retain protection even if world spawning is unavailable.
 for item in drops.iter_mut(){
  item.target=Some(owner);item.age=ItemDrop::UNLIMITED_LIFETIME;
  // If the clamped location was actually verified clear/loaded, protect
  // the existing owner-bound fallback items there if grave spawn refuses.
  if emergency{item.position=grave_pos;item.velocity=[0.;3];item.no_gravity=true;}
 }
 let data:StackList<ItemResource>=drops.iter().filter(|d|d.stack.count()>0).map(|d|Some((ItemResource::of(&d.stack),d.stack.count()))).collect();
 if data.is_empty(){return}
 let Some(grave)=level.spawn_mob(h,KIND,grave_pos,SpawnReason::MobSummoned)else{return};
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
 super::maid_inventory::drop_storage(h,id,drops,false,false);
 for d in &mut drops[n..]{d.target=owner;d.age=ItemDrop::UNLIMITED_LIFETIME;}
}

#[test]fn original_grave_center_and_dimension_height_clamp(){
 assert_eq!(original_grave_anchor([-2.9,65.9,4.6],-64,384),Some(([-2.5,65.,4.5],false)));
 assert_eq!(original_grave_anchor([1.2,-100.,2.8],-64,384),Some(([1.5,-59.,2.5],true)));
 assert_eq!(original_grave_anchor([1.2,900.,2.8],0,256),Some(([1.5,254.,2.5],true)));
 assert!(original_grave_anchor([f64::NAN,3.,0.],-64,384).is_none());
 assert!(original_grave_anchor([0.,3.,0.],i32::MAX,384).is_none());
 assert!(original_grave_anchor([0.,3.,0.],0,6).is_none());
}
#[test]fn emergency_grave_uses_only_bounded_confirmed_cells(){
 let p=[1.5,-59.,2.5];let mut calls=0;
 assert_eq!(emergency_grave_anchor(p,-64,384,|a|{calls+=1;a==[1.5,-58.,2.5]}),Some([1.5,-58.,2.5]));
 assert!(calls<=15);
 calls=0;assert_eq!(emergency_grave_anchor(p,-64,384,|_|{calls+=1;false}),None);assert!(calls<=90);
 assert_eq!(emergency_grave_anchor([0.5,254.,0.5],0,256,|a|a==[0.5,253.,0.5]),Some([0.5,253.,0.5]));
}
#[test]fn curse_requires_known_unprotected_applied_enchantment(){
 use mod_api::prelude::ItemsHost;
 let mut h=mod_api::testing::FakeHost::new();let id=Identifier::parse_namespaced("minecraft:stone").unwrap();h.registries.resolve_items([id.clone()]).unwrap();
 let p=ItemStack::of(h.item_key(&id).unwrap());let mut c=p.clone();
 c.set_components([("minecraft:enchantments".into(),Tag::Compound([("minecraft:vanishing_curse".into(),Tag::Int(1))].into()))].into()).unwrap();
 assert!(!vanishes_with_tag(&p,Some(false)));assert!(vanishes_with_tag(&c,Some(false)));
 assert!(!vanishes_with_tag(&c,Some(true)));assert!(!vanishes_with_tag(&c,None));
}

