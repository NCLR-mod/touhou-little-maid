//! Persistent item interactions. All authoritative inventory changes run on the server.
use mod_api::*;
use super::{maid_inventory as inv, MAID, OWNER, WAIT, owner_id, ui};
const NS:&str="touhou_little_maid:";
const KEY:&str="tlm_data";
static IDENTITY:AttachmentType<String>=AttachmentType{
 namespace:"touhou_little_maid", name:"portable_identity",default:String::new,
 codec:Some(AttachmentCodec{encode:|s|Ok([("id".into(),Tag::String(s.as_str().into()))].into()),decode:|d|str_tag(d,"id").ok_or(AttachmentError::Decode)}), copy_on_death:false,sync:false};
pub static SCHEDULE:AttachmentType<Compound>=AttachmentType{
 namespace:"touhou_little_maid",name:"schedule",default:Compound::new,
 codec:Some(AttachmentCodec{encode:|d|Ok(d.clone()),decode:|d|Ok(d.clone())}),copy_on_death:false,sync:false};

pub fn str_tag(d:&Compound,k:&str)->Option<String>{match d.get(&k.into())?{Tag::String(s)=>Some(s.to_string_lossy()),_=>None}}
pub fn int_tag(d:&Compound,k:&str)->Option<i32>{match d.get(&k.into())?{Tag::Int(n)=>Some(*n),_=>None}}
fn compound(d:&Compound,k:&str)->Option<Compound>{match d.get(&k.into())?{Tag::Compound(n)=>Some(n.clone()),_=>None}}
pub fn sub(host:&dyn Host,stack:&ItemStack)->Compound{
 match ItemResource::of(stack).value(host,&ComponentId::new("minecraft:custom_data").unwrap()){
  Some(Tag::Compound(d))=>compound(&d,KEY).unwrap_or_default(),_=>Compound::new()
 }
}
pub(crate) fn tagged(host:&dyn Host,mut stack:ItemStack,data:Compound)->Option<ItemStack>{
 let mut patch=stack.components().map(|p|p.as_nbt().clone()).unwrap_or_default();
 let mut custom=match ItemResource::of(&stack).value(host,&ComponentId::new("minecraft:custom_data")?){Some(Tag::Compound(d))=>d,_=>Compound::new()};
 custom.insert(KEY.into(),Tag::Compound(data));
 patch.insert("minecraft:custom_data".into(),Tag::Compound(custom));
 stack.set_components(patch).ok()?;
 Some(stack)
}
pub(crate) fn new_stack(h:&dyn Host,name:&str)->Option<ItemStack>{Some(ItemStack::of(h.item_key(&Identifier::parse_namespaced(&format!("{NS}{name}"))?)?))}
pub fn identity(h:&mut dyn ServerHost,e:EntityRef)->Option<String>{
 let holder=Holder::Entity(e.id());
 if let Some(v)=IDENTITY.get_existing(h,holder).ok().flatten().filter(|s|!s.is_empty()){return Some(v)}
 let uuid=format!("{:032x}",e.uuid(h)?);IDENTITY.set(h,holder,uuid.clone()).ok()?;Some(uuid)
}
fn replace(h:&mut dyn ServerHost,tx:&Transaction,place:&ItemPlace,old:&ItemStack,new:Option<&ItemStack>)->Result<(),()>{
 let strict=ItemPlace::Strict(Box::new(place.clone()));
 if strict.extract(h,tx,&ItemResource::of(old),old.count())!=old.count(){return Err(())}
 if let Some(s)=new{if strict.insert(h,tx,&ItemResource::of(s),s.count())!=s.count(){return Err(())}}
 Ok(())
}
fn change(h:&mut dyn ServerHost,p:PlayerRef,hand:Hand,old:&ItemStack,new:ItemStack)->bool{
 h.transaction(|h,tx|replace(h,tx,&ItemPlace::PlayerHand{player:p.uuid(),hand},old,Some(&new))).is_ok()
}
fn msg(h:&mut dyn ServerHost,p:PlayerRef,k:&str){let _=p.action_bar(h,ui(k));}
fn current_dim(h:&dyn Host,level:LevelRef)->Option<String>{level.dimension().id(h)}
fn capture_data(h:&mut dyn ServerHost,e:EntityRef,owner:u128)->Option<Compound>{
 let l=h.living(e)?;
 if l.alive(h)!=Some(true)||l.is_sleeping(h)==Some(true){return None}
 let data=inv::BAG.get_existing(h,Holder::Entity(e.id())).ok()?.unwrap_or_default();
 let bag=(ITEM_STACKS.encode)(&data).ok()?;
 let mut d=Compound::new();
 d.insert("owner".into(),Tag::String(format!("{owner:032x}").as_str().into()));
 d.insert("identity".into(),Tag::String(identity(h,e)?.as_str().into()));
 d.insert("health".into(),Tag::Float(l.health(h)?.to_bits()));
 d.insert("favor".into(),Tag::Int(inv::favor(h,e.id())));
 d.insert("work".into(),Tag::Int(inv::work_mode(h,e.id()) as i32));
 d.insert("attack".into(),Tag::Int(inv::attacking(h,e.id()) as i32));
 d.insert("wait".into(),Tag::Int(super::waiting(h,e.id()) as i32));
 d.insert("stand".into(),Tag::Int(inv::standing(h,e.id()) as i32));
 d.insert("invulnerable".into(),Tag::Int(e.permanently_invulnerable(h).unwrap_or(false) as i32));
 if let Some(s)=SCHEDULE.get_existing(h,Holder::Entity(e.id())).ok().flatten(){d.insert("schedule".into(),Tag::Compound(s));}
 d.insert("bag".into(),Tag::Compound(bag));
 if let Some(home)=inv::HOME.get_existing(h,Holder::Entity(e.id())).ok().flatten(){d.insert("home".into(),Tag::Compound(home));}
 d.insert("pickup".into(),Tag::Int(inv::pickup(h,e.id()) as i32));
 d.insert("model".into(),Tag::Int(super::skins::chosen(h,e.id())));
 if let Some(n)=e.name(h){d.insert("name".into(),Tag::String(n.as_str().into()));}
 for (i,slot) in inv::EQ.iter().enumerate(){if let Some(s)=l.equipment(h,*slot){d.insert(format!("eq{i}").as_str().into(),Tag::Compound(s.to_nbt(h)?));}}
 Some(d)
}
fn restore(h:&mut dyn ServerHost,e:EntityRef,p:PlayerRef,data:Option<&Compound>)->Result<(),()>{
 let holder=Holder::Entity(e.id());
 OWNER.set(h,holder,format!("{:032x}",p.uuid())).map_err(|_|())?;
 if let Some(d)=data {
  let ident=str_tag(d,"identity").ok_or(())?;
  IDENTITY.set(h,holder,ident).map_err(|_|())?;
  let bag=(ITEM_STACKS.decode)(&compound(d,"bag").ok_or(())?).map_err(|_|())?;
  inv::BAG.set(h,holder,bag).map_err(|_|())?;
  let favor=int_tag(d,"favor").ok_or(())?.clamp(0,384);
  inv::FAVOR.set(h,holder,favor).map_err(|_|())?;
  inv::update_favor_attributes(h,e,favor);
  let l=h.living(e).ok_or(())?;
  if let Some(Tag::Float(hp))=d.get(&"health".into()){
   let hp=f32::from_bits(*hp);let max=l.max_health(h).ok_or(())?;if !hp.is_finite()||hp<=0.||!l.set_health(h,hp.min(max)){return Err(())}
  }else{return Err(())}
  for (i,slot) in inv::EQ.iter().enumerate(){if let Some(n)=compound(d,&format!("eq{i}")){
    let s=ItemStack::from_nbt(h,&n).ok_or(())?;
    if l.set_equipment(h,*slot,Some(s))!=Ok(true){return Err(())}
  }}
  WAIT.set(h,holder,int_tag(d,"wait")==Some(1)).map_err(|_|())?;
  inv::STAND.set(h,holder,int_tag(d,"stand")==Some(1)).map_err(|_|())?;
  inv::WORK.set(h,holder,int_tag(d,"work").unwrap_or(0).clamp(0,25)).map_err(|_|())?;
  inv::ATTACK.set(h,holder,int_tag(d,"attack")==Some(1)).map_err(|_|())?;
  if let Some(s)=compound(d,"schedule"){SCHEDULE.set(h,holder,s).map_err(|_|())?;}
  if let Some(s)=compound(d,"home"){inv::HOME.set(h,holder,s).map_err(|_|())?;}
  inv::PICKUP.set(h,holder,int_tag(d,"pickup")!=Some(0)).map_err(|_|())?;
  super::skins::MODEL.set(h,holder,int_tag(d,"model").unwrap_or(0).clamp(0,3)).map_err(|_|())?;
  if int_tag(d,"invulnerable")==Some(1) && !e.set_invulnerable(h,true){return Err(())}
  if let Some(n)=str_tag(d,"name"){e.set_custom_name(h,Some(Text::literal(n))).map_err(|_|())?;}
 }
 Ok(())
}
pub fn interact(h:&mut dyn ServerHost,e:EntityRef,p:PlayerRef,hand:Hand)->bool{
 let place=ItemPlace::PlayerHand{player:p.uuid(),hand};
 let Some(stack)=place.stack(h)else{return false};
 let id=stack.item().id(h);let Some(n)=id.strip_prefix(NS)else{return false};
 match n{
  "servant_bell"=>{
   if let Some(ident)=identity(h,e){
    let mut d=Compound::new();d.insert("maid".into(),Tag::String(ident.as_str().into()));
    if let Some(dim)=e.level(h).and_then(|l|current_dim(h,l)){d.insert("dimension".into(),Tag::String(dim.as_str().into()));}
    if let Some(at)=e.position(h){for (i,v) in at.iter().enumerate(){d.insert(format!("pos{i}").as_str().into(),Tag::Int(v.floor() as i32));}}
    if let Some(s)=tagged(h,stack.clone(),d){if change(h,p,hand,&stack,s){msg(h,p,"bell_bound");}}
   }true
  }
  "kappa_compass"=>{
    let holder=Holder::Entity(e.id());
    if p.entity().is_shift_key_down(h)==Some(true){let _=SCHEDULE.remove(h,holder);msg(h,p,"schedule_cleared");return true}
    let data=sub(h,&stack);
    if int_tag(&data,"count").unwrap_or(0)==0 {msg(h,p,"schedule_empty");return true}
    if e.level(h).and_then(|l|current_dim(h,l))!=str_tag(&data,"dimension"){msg(h,p,"schedule_dimension");return true}
    if SCHEDULE.set(h,holder,data).is_ok(){msg(h,p,"schedule_applied");}true
  }
  "smart_slab_empty"|"camera"=>{
    if n=="smart_slab_empty" && !sub(h,&stack).is_empty(){msg(h,p,"portable_filled");return true}
    let Some(d)=capture_data(h,e,p.uuid())else{msg(h,p,"portable_failed");return true};
    let Some(base)=new_stack(h,if n=="camera"{"photo"}else{"smart_slab_empty"})else{return true};
    let Some(saved)=tagged(h,base,d)else{return true};
    let success=h.transaction(|h,tx|{
      if n=="camera"{
       let mut next=stack.clone();let damage=next.damage().saturating_add(1);
       next.set_damage(damage);
       if p.has_infinite_materials(h)!=Some(true){replace(h,tx,&place,&stack,if damage>=50{None}else{Some(&next)})?;}
       super::give::give(h,tx,p.uuid(),&saved)?;
      }else{replace(h,tx,&place,&stack,Some(&saved))?;}
      if !e.remove(h,RemovalReason::Discarded){return Err(())}
      Ok::<(),()>(())
    }).is_ok();
    msg(h,p,if success{"portable_captured"}else{"portable_failed"});
    if success{p.entity().play_sound(h,"minecraft:entity.player.splash",0.7,1.);let _=p.set_item_cooldown(h,&id,20);}
    true
  }
  _=>false
 }
}

pub fn inspect_id(h:&mut dyn ServerHost,e:EntityRef,p:PlayerRef,hand:Hand)->bool{
 let Some(stack)=(ItemPlace::PlayerHand{player:p.uuid(),hand}).stack(h)else{return false};
 if stack.item().id(h)!="touhou_little_maid:entity_id_copy"{return false}
 if let Some(k)=e.kind(h){let id=k.id(h);let mut d=Compound::new();d.insert("entity".into(),Tag::String(id.as_str().into()));if let Some(s)=tagged(h,stack.clone(),d){let _=change(h,p,hand,&stack,s);}let _=p.action_bar(h,Text::literal(id));}
 true
}
pub fn tooltip(h:&dyn Host,stack:&ItemStack,lines:&mut Vec<(Text,u32)>){
 let d=sub(h,stack);
 if stack.item().id(h)=="touhou_little_maid:smart_slab_empty" && !d.is_empty(){lines.push((ui("portable_filled"),0xffaaaaaa));}
 for k in ["entity","name","dimension"]{if let Some(v)=str_tag(&d,k){lines.push((Text::literal(v),0xffaaaaaa));}}
 if stack.item().id(h)=="touhou_little_maid:wireless_io"{lines.push((ui(if int_tag(&d,"export")==Some(1){"wireless_export"}else{"wireless_import"}),0xffaaaaaa));lines.push((ui(if int_tag(&d,"blacklist")==Some(1){"wireless_blacklist"}else{"wireless_whitelist"}),0xffaaaaaa));for i in 0..9{if let Some(v)=str_tag(&d,&format!("filter{i}")){lines.push((Text::literal(v),0xffaaaaaa));}}}
 if let Some(n)=int_tag(&d,"count"){lines.push((Text::literal(format!("{n}/3")),0xffaaaaaa));}
}
fn clear_for_teleport(h:&mut dyn ServerHost,e:EntityRef){
 let holder=Holder::Entity(e.id());let _=WAIT.set(h,holder,false);let _=inv::STAND.set(h,holder,false);if let Some(m)=h.mob(e){m.stop(h);m.set_no_ai(h,false);}
}
pub fn recall(port:&ItemActions,h:&mut dyn ServerHost,p:PlayerRef,stack:&ItemStack)->bool{
 let id=stack.item().id(h);
 let single=id=="touhou_little_maid:servant_bell";
 if !single && id!="touhou_little_maid:trumpet"{return false}
 let d=sub(h,stack);let target=str_tag(&d,"maid");
 if single&&target.is_none(){msg(h,p,"bell_unbound");return true}
 let Some(level)=p.level(h)else{return true};let Some(at)=p.entity().position(h)else{return true};
 let entities:Vec<_>=port.maids.lock().unwrap_or_else(|e|e.into_inner()).values().map(|(e,_)|*e).collect();
 let mut count=0;
 for e in entities{
  if h.entity(e.id())!=Some(e)||owner_id(h,e.id())!=Some(p.uuid())||e.level(h)!=Some(level)||h.living(e).and_then(|l|l.alive(h))!=Some(true){continue}
  if single && identity(h,e)!=target{continue}
  if let Some(l)=h.living(e){
   for offset in [[1.,0.],[-1.,0.],[0.,1.],[0.,-1.],[0.,0.]]{
    if l.random_teleport(h,[at[0]+offset[0],at[1],at[2]+offset[1]],None){clear_for_teleport(h,e);count+=1;break}
   }
  }
 }
 if count==0{msg(h,p,"recall_missing");}else{p.entity().play_sound(h,"minecraft:block.bell.use",0.8,1.);msg(h,p,"recall_success");}
 let _=p.set_item_cooldown(h,&id,if single{20}else{200});true
}
impl ItemActions {
 pub fn item_on_block(&self,h:&mut dyn ServerHost,p:PlayerRef,hand:Hand,stack:&ItemStack,pos:[i32;3],face:[i32;3])->Option<InteractionResult>{
  let id=stack.item().id(h);let n=id.strip_prefix(NS)?;
  let level=p.level(h)?;let dim=current_dim(h,level)?;
  if n=="chair"{return super::chair::place(h,p,hand,stack,pos,face);}
  if n=="maid_egg"{
   let at=[(pos[0]+face[0]) as f64+0.5,(pos[1]+face[1]) as f64,(pos[2]+face[2]) as f64+0.5];
   let creative=p.has_infinite_materials(h)==Some(true);
   let place=ItemPlace::Strict(Box::new(ItemPlace::PlayerHand{player:p.uuid(),hand}));
   let resource=ItemResource::of(stack);
   super::log::crumb(h,&format!("egg_use at {pos:?} face {face:?} creative={creative}"));
   let r=h.transaction(|h,tx|{
    if !creative && place.extract(h,tx,&resource,1)!=1{return Err(())}
    level.spawn_mob(h,MAID,at,SpawnReason::SpawnItemUse).ok_or(())?;
    Ok::<(),()>(())
   });
   super::log::crumb(h,if r.is_ok(){"egg_spawn_ok"}else{"egg_spawn_failed"});
   return Some(InteractionResult::SuccessServer)
  }
  if n=="kappa_compass"{
   let mut d=sub(h,stack);
   if p.entity().is_shift_key_down(h)==Some(true){d=Compound::new();}
   else{
    let count=int_tag(&d,"count").unwrap_or(0).clamp(0,3);
    if count>=3{msg(h,p,"schedule_full");return Some(InteractionResult::Consume)}
    if count>0&&str_tag(&d,"dimension").as_deref()!=Some(&dim){msg(h,p,"schedule_dimension");return Some(InteractionResult::Consume)}
    if count>0{let first=point(&d,0)?;if (0..3).map(|i|(first[i] as f64-pos[i] as f64).powi(2)).sum::<f64>()>4096.{msg(h,p,"schedule_far");return Some(InteractionResult::Consume)}}
    for (i,v) in pos.iter().enumerate(){d.insert(format!("p{count}_{i}").as_str().into(),Tag::Int(*v));}
    d.insert("count".into(),Tag::Int(count+1));d.insert("dimension".into(),Tag::String(dim.as_str().into()));
   }
   if let Some(new)=tagged(h,stack.clone(),d){if change(h,p,hand,stack,new){msg(h,p,"schedule_recorded");}}
   return Some(InteractionResult::SuccessServer)
  }
  if n=="wireless_io"{
   if hand!=Hand::Main{return None}
   if !level.block(h,pos).is_some_and(|b|matches!(b.id(h).as_str(),"minecraft:chest"|"minecraft:trapped_chest"|"minecraft:barrel")){return None}
   let Some(be)=h.block_entity(level,pos)else{return None};
   if be.lock(h).is_some_and(|d|!d.is_empty()){return Some(InteractionResult::Consume)}
   let mut d=sub(h,stack);
   d.insert("dimension".into(),Tag::String(dim.as_str().into()));
   for (i,v) in pos.iter().enumerate(){d.insert(format!("chest{i}").as_str().into(),Tag::Int(*v));}
   if let Some(s)=tagged(h,stack.clone(),d){if change(h,p,hand,stack,s){msg(h,p,"wireless_bound");}}
   return Some(InteractionResult::SuccessServer)
  }
  if !matches!(n,"smart_slab_init"|"smart_slab_empty"|"photo"){return None}
  let d=sub(h,stack);let stored=n!="smart_slab_init";
  if stored && d.is_empty(){return Some(InteractionResult::Consume)}
  if (stored||!d.is_empty()) && str_tag(&d,"owner").as_deref()!=Some(&format!("{:032x}",p.uuid())){msg(h,p,"not_owner");return Some(InteractionResult::Consume)}
  if face!=[0,1,0] || !(1..=2).all(|dy|level.block(h,[pos[0],pos[1]+dy,pos[2]]).is_some_and(|b|b.id(h)=="minecraft:air")){
   msg(h,p,"portable_space");return Some(InteractionResult::Consume)
  }
  if stored{
   let key=str_tag(&d,"identity");
   let all:Vec<_>=self.maids.lock().unwrap_or_else(|e|e.into_inner()).values().map(|(e,_)|*e).collect();
   for e in all{if h.entity(e.id())==Some(e) && identity(h,e)==key{msg(h,p,"portable_duplicate");return Some(InteractionResult::Consume)}}
  }
  let next=if n=="photo"{None}else{Some(new_stack(h,"smart_slab_empty")?)};
  let place=ItemPlace::PlayerHand{player:p.uuid(),hand};
  let success=h.transaction(|h,tx|{
   replace(h,tx,&place,stack,next.as_ref())?;
   let e=level.spawn_mob(h,MAID,[pos[0] as f64+0.5,pos[1] as f64+1.,pos[2] as f64+0.5],SpawnReason::SpawnItemUse).ok_or(())?;
   restore(h,e,p,stored.then_some(&d))?;
   Ok::<(),()>(())
  }).is_ok();
  msg(h,p,if success{"portable_released"}else{"portable_failed"});
  Some(InteractionResult::SuccessServer)
 }
}
fn point(d:&Compound,n:i32)->Option<[i32;3]>{Some([int_tag(d,&format!("p{n}_0"))?,int_tag(d,&format!("p{n}_1"))?,int_tag(d,&format!("p{n}_2"))?])}
/// Travel to the recorded daily locations. Return true when this step owns navigation.
pub fn scheduled(h:&mut dyn ServerHost,level:LevelRef,e:EntityRef)->bool{
 let Some(d)=SCHEDULE.get_existing(h,Holder::Entity(e.id())).ok().flatten()else{return false};
 if current_dim(h,level)!=str_tag(&d,"dimension"){return false}
 let t=level.day_time(h).unwrap_or(0).rem_euclid(24000);
 let phase=if t<1000||t>=12000&&t<14000{1}else if t>=14000&&t<23000{2}else{0};
 let Some(pos)=point(&d,phase).or_else(||point(&d,0))else{return false};
 let target=[pos[0] as f64+0.5,pos[1] as f64+1.,pos[2] as f64+0.5];
 let Some(at)=e.position(h)else{return false};
 let Some(m)=h.mob(e)else{return false};
 if (0..3).map(|i|(at[i]-target[i]).powi(2)).sum::<f64>()>4. {m.move_to(h,target,0.5);return true}
 if phase!=0{
  m.stop(h);
  // 日程睡觉：床边睡下即结算好感（原版 SLEEP +2，冷却 24000）。
  if phase==1 && level.game_time(h).unwrap_or(0)%200==0 && bed_near(h,level,pos) {
   super::maid_inventory::favor_apply(h,e,"sleep",2,24000);
  }
  return true
 }
 false
}
/// 睡觉点周围是否有床（原版用女仆床，这里接受任意床方块）。
fn bed_near(h:&dyn Host,level:LevelRef,pos:[i32;3])->bool {
 for dy in -1..=1 {for dx in -2..=2 {for dz in -2..=2 {
  let p=[pos[0]+dx,pos[1]+dy,pos[2]+dz];
  if level.block(h,p).is_some_and(|b|b.id(h).ends_with("_bed")){return true}
 }}}
 false
}


#[derive(Clone)]
pub struct ItemActions {
 pub maids:std::sync::Arc<std::sync::Mutex<std::collections::HashMap<u32,(EntityRef,String)>>>,
}
#[mod_api::horizon_part]
impl ItemPart for ItemActions{
 fn use_item(&self,side:HostSide<'_>,event:&mut UseItemEvent<'_>)->Option<InteractionResult>{
  let HostSide::Server(h)=side else{return Some(InteractionResult::Consume)};
  let p=h.player(event.player)?;if p.is_spectator(h)!=Some(false){return None}
  if event.stack.item().id(h)=="touhou_little_maid:power_point"{super::altar::use_power(h,p,event.hand,event.stack);return Some(InteractionResult::SuccessServer)}
  if recall(self,h,p,event.stack){return Some(InteractionResult::SuccessServer)}
  if event.stack.item().id(h)=="touhou_little_maid:wireless_io"{
   if event.hand!=Hand::Main{return None}
   let mut d=sub(h,event.stack);
   if p.entity().is_shift_key_down(h)==Some(true){
    if let Some(s)=(ItemPlace::PlayerHand{player:p.uuid(),hand:Hand::Off}).stack(h){
     let item=s.item().id(h);let mut found=false;
     for i in 0..9{let k=format!("filter{i}");if str_tag(&d,&k).as_deref()==Some(&item){d.remove(&k.as_str().into());found=true;break}}
     if !found{for i in 0..9{let k=format!("filter{i}");if str_tag(&d,&k).is_none(){d.insert(k.as_str().into(),Tag::String(item.as_str().into()));break}}}
     msg(h,p,"wireless_filter");
    }else{let b=(int_tag(&d,"blacklist")!=Some(1)) as i32;d.insert("blacklist".into(),Tag::Int(b));msg(h,p,if b==1{"wireless_blacklist"}else{"wireless_whitelist"});}
   }else{let n=(int_tag(&d,"export")!=Some(1)) as i32;d.insert("export".into(),Tag::Int(n));msg(h,p,if n==1{"wireless_export"}else{"wireless_import"});}
   if let Some(s)=tagged(h,event.stack.clone(),d){let _=change(h,p,event.hand,event.stack,s);}
   return Some(InteractionResult::SuccessServer)
  }
  if event.stack.item().id(h)=="touhou_little_maid:extinguisher"{msg(h,p,"extinguisher_maid_only");return Some(InteractionResult::Consume)}
  None
 }
 fn use_on(&self,side:HostSide<'_>,event:&mut UseOnEvent<'_>)->Option<InteractionResult>{
  let HostSide::Server(h)=side else{return Some(InteractionResult::Consume)};
  let p=h.player(event.player)?;if p.is_spectator(h)!=Some(false){return None}
  self.item_on_block(h,p,event.hand,event.stack,event.pos,event.face)
 }
}
