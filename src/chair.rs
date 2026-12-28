//! Original default cushion as a safe native seat for players and their maids.
use mod_api::*;
pub const KIND:&str="touhou_little_maid:chair";
const MODEL:&str="touhou_little_maid:fairy/cushion";
static MESH:std::sync::Mutex<Option<ModelRef>>=std::sync::Mutex::new(None);
pub fn models()->Vec<String>{vec![MODEL.to_owned()]}
pub fn refresh(h:&dyn ClientHost){
 let Some(id)=Identifier::parse_namespaced(MODEL)else{return};
 if let Ok(m)=h.render_assets().model(&id){*MESH.lock().unwrap_or_else(|e|e.into_inner())=Some(m);}
}
pub struct Renderer;
impl EntityRenderer for Renderer{fn submit(&self,e:&EntityRenderState,d:&mut dyn BlockEntityDrawContext)->Result<(),String>{
 let Some(m)=*MESH.lock().unwrap_or_else(|e|e.into_inner())else{return Err("cushion model not ready".into())};
 d.push();d.rotate_about([0.,1.,0.],-e.yaw,[0.;3]);let r=d.model(m,0xffffffff);d.pop();r.map_err(|err|format!("{err:?}"))
}}
pub fn join(h:&mut dyn ServerHost,e:EntityRef){
 if let Some(m)=h.mob(e){let _=m.set_no_ai(h,true);let _=m.set_persistence_required(h);let _=m.set_can_pick_up_loot(h,false);}
 let _=e.set_invulnerable(h,true);
}
pub fn place(h:&mut dyn ServerHost,p:PlayerRef,hand:Hand,stack:&ItemStack,pos:[i32;3],face:[i32;3])->Option<InteractionResult>{
 if hand!=Hand::Main||face!=[0,1,0]||p.is_spectator(h)!=Some(false){return Some(InteractionResult::Consume)}
 let l=p.level(h)?;let q=[pos[0],pos[1]+1,pos[2]];
 if !l.block(h,q).is_some_and(|b|b.id(h)=="minecraft:air"){return Some(InteractionResult::Consume)}
 let at=[q[0]as f64+0.5,q[1]as f64,q[2]as f64+0.5];let creative=p.has_infinite_materials(h)==Some(true);
 if l.entities_in(h,[at[0]-0.5,at[1],at[2]-0.5],[at[0]+0.5,at[1]+0.5,at[2]+0.5]).is_some_and(|es|es.into_iter().any(|e|e.kind(h).is_some_and(|k|k.id(h)==KIND))){return Some(InteractionResult::Consume)}
 let place=ItemPlace::Strict(Box::new(ItemPlace::PlayerHand{player:p.uuid(),hand}));
 let mut made=None;
 let result=h.transaction(|h,tx|{
  if !creative&&place.extract(h,tx,&ItemResource::of(stack),1)!=1{return Err(())}
  let e=l.spawn_mob(h,KIND,at,SpawnReason::SpawnItemUse).ok_or(())?;made=Some(e);
  super::OWNER.set(h,Holder::Entity(e.id()),format!("{:032x}",p.uuid())).map_err(|_|())
 }).is_ok();
 if !result{if let Some(e)=made{let _=e.discard(h);}}
 Some(InteractionResult::SuccessServer)
}
pub fn interact(h:&mut dyn ServerHost,e:EntityRef,p:PlayerRef,hand:Hand)->bool{
 if hand!=Hand::Main||p.is_spectator(h)!=Some(false)||p.is_fake(h)!=Some(false){return true}
 if p.entity().is_shift_key_down(h)==Some(true){
  if super::owner_id(h,e.id())!=Some(p.uuid()){let _=p.action_bar(h,Text::literal("只有坐垫主人可以收回。"));return true}
  if e.passengers(h).is_none_or(|es|!es.is_empty()){let _=p.action_bar(h,Text::literal("请先让乘坐者离开坐垫。"));return true}
  let Some(stack)=super::maid_items::new_stack(h,"chair")else{return true};
  // Give and discard in the same transaction; if removal fails, rollback
  // inventory insertion and preserve the seat rather than duplicate it.
  let ok=h.transaction(|h,tx|{super::give::give(h,tx,p.uuid(),&stack)?;if !e.discard(h){return Err(())}Ok::<(),()>(())}).is_ok();
  if !ok{let _=p.action_bar(h,Text::literal("背包空间不足，坐垫仍保留。"));}
  return true
 }
 if e.passengers(h).is_some_and(|es|es.is_empty())&&p.entity().vehicle(h).is_none(){let _=p.entity().start_riding(h,e,true);}
 true
}
pub fn manage_maid(h:&mut dyn ServerHost,maid:EntityRef,wait:bool,fish:bool){
 let Some(owner)=super::owner_id(h,maid.id())else{return};
 if let Some(v)=maid.vehicle(h){
  if v.kind(h).is_some_and(|k|k.id(h)==KIND)&&!wait&&!fish{let _=maid.stop_riding(h);}
  return
 }
 if !wait&&!fish{return}
 let (Some(a),Some(l))=(maid.position(h),maid.level(h))else{return};
 let Some(es)=l.entities_in(h,[a[0]-2.5,a[1]-1.,a[2]-2.5],[a[0]+2.5,a[1]+1.,a[2]+2.5])else{return};
 for e in es.into_iter().take(24){
  if e.kind(h).is_some_and(|k|k.id(h)==KIND)&&super::owner_id(h,e.id())==Some(owner)&&e.passengers(h).is_some_and(|p|p.is_empty()){
   if fish {
    let Some(q)=e.block_position(h)else{continue};let mut water=false;
    for x in -2..=2{for z in -2..=2{water|=l.block(h,[q[0]+x,q[1]-1,q[2]+z]).is_some_and(|b|b.id(h)=="minecraft:water")||l.block(h,[q[0]+x,q[1],q[2]+z]).is_some_and(|b|b.id(h)=="minecraft:water");}}
    if !water{continue}
   }
   let _=maid.start_riding(h,e,true);break
  }
 }
}

pub fn drop_if_killed(h:&mut dyn ServerHost,id:u32,drops:&mut Vec<ItemDrop>){
 if let (Some(pos),Some(stack))=(h.entity(id).and_then(|e|e.position(h)),super::maid_items::new_stack(h,"chair")){
  let mut d=ItemDrop::new(stack,pos,[0.,0.1,0.],10);d.target=super::owner_id(h,id);drops.push(d);
 }
}
