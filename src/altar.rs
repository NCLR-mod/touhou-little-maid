//! Native implementation of the original six-pillar altar pattern, using
//! persistent player escrow rather than replacing the world's 38 blocks.
use mod_api::*;
use super::{maid_film,maid_items,MAID};
const WOOL:[[i32;3];20]=[[2,0,0],[5,0,0],[2,1,0],[5,1,0],[2,2,0],[5,2,0],[1,3,0],[2,3,0],[3,3,0],[4,3,0],[5,3,0],[6,3,0],[2,4,0],[5,4,0],[1,5,0],[2,5,0],[3,5,0],[4,5,0],[5,5,0],[6,5,0]];
const POSTS:[[i32;2];6]=[[0,2],[7,2],[0,5],[7,5],[2,7],[5,7]];
const COMMON:[&str;5]=["minecraft:lapis_lazuli","minecraft:gold_ingot","minecraft:redstone","minecraft:iron_ingot","minecraft:coal"];
pub static POWER:AttachmentType<i32>=AttachmentType{namespace:"touhou_little_maid",name:"power_points_hundredths",default:||0,codec:Some(AttachmentCodec{encode:|n|Ok([("power".into(),Tag::Int(*n))].into()),decode:|d| match d.get(&"power".into()){Some(Tag::Int(n))=>Ok((*n).clamp(0,500)),_=>Err(AttachmentError::Decode)}}),copy_on_death:true,sync:true};
static ALTAR:AttachmentType<Compound>=AttachmentType{namespace:"touhou_little_maid",name:"altar_escrow",default:Compound::new,codec:Some(AttachmentCodec{encode:|d|Ok(d.clone()),decode:|d|Ok(d.clone())}),copy_on_death:true,sync:false};
pub fn points(h:&mut dyn ServerHost,u:u128)->i32{POWER.get_existing(h,Holder::Player(u)).ok().flatten().unwrap_or(0).clamp(0,500)}
fn msg(h:&mut dyn ServerHost,p:PlayerRef,s:impl Into<String>){let _=p.action_bar(h,Text::literal(s.into()));}
fn at(core:[i32;3],r:i32,x:i32,y:i32,z:i32)->[i32;3]{let (x,z)=(x-4,z);let (dx,dz)=match r.rem_euclid(4){0=>(x,z),1=>(-z,x),2=>(-x,-z),_=>(z,-x)};[core[0]+dx,core[1]+y-3,core[2]+dz]}
fn is_log(k:&str)->bool{k.ends_with("_log")||k.ends_with("_wood")||k.ends_with("_stem")||k.ends_with("_hyphae")}
fn pattern(h:&dyn Host,l:LevelRef,core:[i32;3],r:i32)->bool{
 WOOL.iter().all(|[x,y,z]|l.block(h,at(core,r,*x,*y,*z)).is_some_and(|b|matches!(b.id(h).as_str(),"minecraft:red_wool"|"minecraft:red_concrete"|"biomesoplenty:redwood_planks"))) &&
 POSTS.iter().all(|[x,z]|(0..3).all(|y|l.block(h,at(core,r,*x,y,*z)).is_some_and(|b|is_log(&b.id(h)))))
}
fn slot_key(n:usize)->String{format!("slot{n}")}
fn slot(h:&dyn Host,d:&Compound,i:usize)->Option<ItemStack>{
 match d.get(&slot_key(i).as_str().into()){Some(Tag::Compound(v))=>ItemStack::from_nbt(h,v),_=>None}
}
fn core(d:&Compound)->Option<([i32;3],i32,String)>{
 Some(([maid_items::int_tag(d,"x")?,maid_items::int_tag(d,"y")?,maid_items::int_tag(d,"z")?],maid_items::int_tag(d,"rotation")?,maid_items::str_tag(d,"dimension")?))
}
fn base(core:[i32;3],r:i32,dim:&str)->Compound{
 [("x".into(),Tag::Int(core[0])),("y".into(),Tag::Int(core[1])),("z".into(),Tag::Int(core[2])),("rotation".into(),Tag::Int(r)),("dimension".into(),Tag::String(dim.into()))].into()
}
fn filled(h:&dyn Host,d:&Compound)->usize{(0..6).filter(|i|slot(h,d,*i).is_some()).count()}
fn paid(h:&mut dyn ServerHost,p:PlayerRef,d:&Compound)->bool{
 h.transaction(|h,tx|{
  for n in 0..6{if let Some(s)=slot(h,d,n){super::give::give(h,tx,p.uuid(),&s)?;}}
  ALTAR.set(h,Holder::Player(p.uuid()),Compound::new()).map_err(|_|())
 }).is_ok()
}
fn recipe(ids:&[String])->Option<bool>{
 if ids.len()!=6||!COMMON.iter().all(|s|ids.iter().filter(|v|v.as_str()==*s).count()==1){return None}
 if ids.iter().any(|s|s=="minecraft:diamond"){Some(false)}
 else if ids.iter().any(|s|s=="touhou_little_maid:film"){Some(true)}else{None}
}
fn craft(h:&mut dyn ServerHost,l:LevelRef,p:PlayerRef,d:&Compound,core_pos:[i32;3],r:i32)->bool{
 let all:Vec<_>=(0..6).filter_map(|i|slot(h,d,i)).collect();
 let ids:Vec<_>=all.iter().map(|s|s.item().id(h)).collect();
 let summon=recipe(&ids);
 let item=super::altar_recipes::lookup(&ids);
 if summon.is_none()&&item.is_none(){if all.len()==6{msg(h,p,"祭坛材料不匹配，空手右键退回或潜行用御币全部退回。");}return false}
 let before=points(h,p.uuid());
 let cost=item.map(|(_,n)|n).unwrap_or(50);
 if before<cost{msg(h,p,format!("P 点不足：{:.2}/{:.2}；材料仍保留。",before as f32/100.,cost as f32/100.));return false}
 if let Some((name,_))=item{
  let (Some(output),Some(dim))=(super::maid_items::new_stack(h,name),l.dimension().id(h))else{return false};
  let cleared=base(core_pos,r,&dim);
  let ok=h.transaction(|h,tx|{super::give::give(h,tx,p.uuid(),&output)?;POWER.set(h,Holder::Player(p.uuid()),before-cost).map_err(|_|())?;ALTAR.set(h,Holder::Player(p.uuid()),cleared).map_err(|_|())}).is_ok();
  if ok{let _=p.entity().play_sound(h,"minecraft:block.enchantment_table.use",0.8,1.2);msg(h,p,format!("祭坛合成：{name}"));}
  else{msg(h,p,"背包空间不足，材料和 P 点保留。");}
  return ok
 }
 let revive=summon.unwrap_or(false);
 let spawn=at(core_pos,r,4,0,4);
 if !(0..2).all(|y|l.block(h,[spawn[0],spawn[1]+y,spawn[2]]).is_some_and(|b|b.id(h)=="minecraft:air")){msg(h,p,"祭坛中央需要两格空气。");return false}
 let film=if revive{
  let Some(s)=all.iter().find(|s|s.item().id(h)==maid_film::KEY)else{return false};
  let Some(f)=maid_film::data(h,s)else{msg(h,p,"胶片没有女仆资料。");return false};
  if maid_items::str_tag(&f,"owner").as_deref()!=Some(&format!("{:032x}",p.uuid())){msg(h,p,"这张胶片不属于你，无法复活。");return false}
  Some(f)
 }else{None};
 let Some(dim)=l.dimension().id(h)else{return false};
 let cleared=base(core_pos,r,&dim);
 let mut spawned=None;
 let result=h.transaction(|h,_|{
  POWER.set(h,Holder::Player(p.uuid()),before-50).map_err(|_|())?;
  ALTAR.set(h,Holder::Player(p.uuid()),cleared.clone()).map_err(|_|())?;
  let e=l.spawn_mob(h,if revive{MAID}else{super::gift_box::KIND},[spawn[0] as f64+0.5,spawn[1] as f64,spawn[2] as f64+0.5],SpawnReason::MobSummoned).ok_or(())?;
  spawned=Some(e);
  if let Some(f)=film.as_ref(){maid_film::restore(h,e,p,f)?;}
  Ok::<(),()>(())
 });
 if result.is_err(){if let Some(e)=spawned{let _=e.discard(h);}msg(h,p,"祭坛召唤失败，材料和 P 点保留。");return false}
 let _=p.entity().play_sound(h,"minecraft:block.enchantment_table.use",0.8,1.2);
 msg(h,p,if revive{"女仆复活成功。"}else{"祭坛召唤成功：打开蛋糕盒，再用蛋糕驯服女仆。"});
 true
}
pub fn click(h:&mut dyn ServerHost,event:&mut RightClickBlockEvent<'_>)->Option<Flow>{
 if event.click.hand!=Hand::Main{return None}
 let p=h.player(event.click.player)?;if p.is_fake(h)!=Some(false)||p.is_spectator(h)!=Some(false){return None}
 let l=p.level(h)?;let dim=l.dimension().id(h)?;let pos=event.click.pos;
 let holder=Holder::Player(p.uuid());let mut d=ALTAR.get_existing(h,holder).ok()?.unwrap_or_default();
 let item=event.click.stack.map(|s|s.item().id(h));
 let gohei=item.as_deref()==Some("touhou_little_maid:hakurei_gohei");
 if gohei{
  if p.entity().is_shift_key_down(h)==Some(true)&&!d.is_empty(){
   *event.cancellation_result=InteractionResult::SuccessServer;
   let refunded=paid(h,p,&d);msg(h,p,if refunded{"祭坛材料已退还。"}else{"背包空间不足，材料仍保留。"});return Some(Flow::Cancel)
  }
  let Some(r)=(0..4).find(|r|pattern(h,l,pos,*r))else{return None};
  *event.cancellation_result=InteractionResult::SuccessServer;
  if core(&d)!=Some((pos,r,dim.clone()))&&filled(h,&d)>0{msg(h,p,"请先潜行使用御币退回上一座祭坛的材料。");return Some(Flow::Cancel)}
  if core(&d)!=Some((pos,r,dim.clone())){d=base(pos,r,&dim);if ALTAR.set(h,holder,d.clone()).is_err(){return Some(Flow::Cancel)}}
  if !craft(h,l,p,&d,pos,r){let n=filled(h,&d);let power=points(h,p.uuid());msg(h,p,format!("祭坛已开启 · 材料 {n}/6 · P {:.2}。右键六根御柱顶端放置材料，空手取回。",power as f32/100.));}
  return Some(Flow::Cancel)
 }
 let (c,r,old_dim)=core(&d)?;if dim!=old_dim{return None}
 let i=POSTS.iter().position(|[x,z]|at(c,r,*x,2,*z)==pos)?;
 *event.cancellation_result=InteractionResult::SuccessServer;
 if !pattern(h,l,c,r){msg(h,p,"祭坛已损坏：潜行右键御币取回材料。");return Some(Flow::Cancel)}
 if let Some(old)=slot(h,&d,i){
  if item.is_none(){
   let ok=h.transaction(|h,tx|{super::give::give(h,tx,p.uuid(),&old)?;d.remove(&slot_key(i).as_str().into());ALTAR.set(h,holder,d.clone()).map_err(|_|())}).is_ok();
   if !ok{msg(h,p,"背包空间不足。");}
  }else{msg(h,p,"该御柱已有材料，空手右键可取回。");}
 }else if let Some(s)=event.click.stack{
  let mut one=s.clone();one.set_count(1).ok()?;
  let nbt=one.to_nbt(h)?;
  let place=ItemPlace::Strict(Box::new(ItemPlace::PlayerHand{player:p.uuid(),hand:Hand::Main}));
  if h.transaction(|h,tx|{if place.extract(h,tx,&ItemResource::of(s),1)!=1{return Err(())}d.insert(slot_key(i).as_str().into(),Tag::Compound(nbt));ALTAR.set(h,holder,d.clone()).map_err(|_|())}).is_ok(){
   let _=p.entity().play_sound(h,"minecraft:entity.item.pickup",0.5,1.2);
   let n=filled(h,&d);if !craft(h,l,p,&d,c,r)&&n<6{msg(h,p,format!("祭坛材料 {n}/6。"));}
  }
 }
 Some(Flow::Cancel)
}
pub fn use_power(h:&mut dyn ServerHost,p:PlayerRef,hand:Hand,stack:&ItemStack)->bool{
 let old=points(h,p.uuid());
 let place=ItemPlace::Strict(Box::new(ItemPlace::PlayerHand{player:p.uuid(),hand}));
 let gain=8.min(500-old);
 let ok=h.transaction(|h,tx|{if place.extract(h,tx,&ItemResource::of(stack),1)!=1{return Err(())}POWER.set(h,Holder::Player(p.uuid()),old+gain).map_err(|_|())}).is_ok();
 if ok{if gain<8{let _=p.give_experience_points(h,((8-gain)/4)as u32);}let _=p.entity().play_sound(h,"minecraft:entity.experience_orb.pickup",0.5,1.2);msg(h,p,format!("P 点：{:.2}/5.00",(old+gain) as f32/100.));}true
}
#[test]fn recipes_and_rotation(){
 let mut names=COMMON.iter().map(|s|s.to_string()).collect::<Vec<_>>();names.push("minecraft:diamond".into());assert_eq!(recipe(&names),Some(false));names[5]="touhou_little_maid:film".into();assert_eq!(recipe(&names),Some(true));names[4]="minecraft:dirt".into();assert_eq!(recipe(&names),None);
 let c=[10,30,10];assert_eq!(at(c,0,4,3,0),c);assert_eq!(at(c,1,0,2,2),[8,29,6]);assert_eq!(WOOL.len()+POSTS.len()*3,38);
}

// Fairy drops represent real auto-collected power orbs. Native item entities
// provide a robust saveable visual carrier; ordinary P items remain usable.
pub fn collect_orbs(h:&mut dyn ServerHost,level:LevelRef){
 let mut collected=std::collections::HashSet::new();
 for p in h.players().server_players().into_iter().filter(|p|p.level(h)==Some(level)&&matches!(p.game_mode(h),Some(GameMode::Survival|GameMode::Adventure))).take(8).collect::<Vec<_>>(){
  let Some(a)=p.entity().position(h)else{continue};
  let Some(near)=level.entities_in(h,[a[0]-1.5,a[1]-0.5,a[2]-1.5],[a[0]+1.5,a[1]+2.,a[2]+1.5])else{continue};
  for e in near.into_iter().take(24){
   if collected.contains(&e.id()){continue}let Some(item)=h.item_entity(e)else{continue};
   let Some(s)=item.stack(h)else{continue};if s.item().id(h)!="touhou_little_maid:power_point"||super::maid_items::int_tag(&super::maid_items::sub(h,&s),"fairy_orb")!=Some(1){continue}
   if item.target(h).is_some(){continue}
   let old=points(h,p.uuid());let value=(s.count() as i32*8).clamp(0,512);let gain=value.min(500-old);
   if POWER.set(h,Holder::Player(p.uuid()),old+gain).is_err(){continue}
   if !e.discard(h){let _=POWER.set(h,Holder::Player(p.uuid()),old);continue}
   collected.insert(e.id());if gain<value{let _=p.give_experience_points(h,((value-gain)/4)as u32);}
   let _=p.entity().play_sound(h,"minecraft:entity.experience_orb.pickup",0.5,1.2);
  }
 }
}
static HUD:std::sync::atomic::AtomicI32=std::sync::atomic::AtomicI32::new(-1);
pub fn client_tick(h:&mut dyn ClientHost){
 use std::sync::atomic::Ordering::Relaxed;
 let value=h.local_player().filter(|p|h.living(p.entity()).and_then(|l|l.equipment(h,EquipmentSlot::MainHand)).is_some_and(|s|matches!(s.item().id(h).as_str(),"touhou_little_maid:hakurei_gohei"|"touhou_little_maid:sanae_gohei"))).map(|p|POWER.get_existing(h,Holder::Player(p.uuid())).ok().flatten().unwrap_or(0)).unwrap_or(-1);
 HUD.store(value,Relaxed);
 display_tick(h);
}
pub fn hud(e:&mut GuiRenderPostEvent<'_>){
 use std::sync::atomic::Ordering::Relaxed;
 let p=HUD.load(Relaxed);if p<0||e.gui_hidden{return}
 e.batch.fill([5.,5.,74.,20.],0x9a171317);e.batch.fill([8.,18.,68.,3.],0xff482736);e.batch.fill([8.,18.,68.*(p as f32/500.).clamp(0.,1.),3.],0xffed4b58);
 e.batch.text(&format!("P {:.2}/5.00",p as f32/100.),[8.,7.],0xffffeeee,true);
}

// Offerings are client-only visual copies of existing escrow, not item
// entities. No second inventory, spawning, pickup, despawn or duplicate drops.
mod display_models { include!("altar_display_models.rs"); }
use std::sync::Mutex;
use std::collections::HashMap;
type Offering=([f64;3],String);
// Sync only the six item IDs and position, never actual escrow stacks/NBT.
static ALTAR_VIEW:AttachmentType<Compound>=AttachmentType{namespace:"touhou_little_maid",name:"altar_visual_only",default:Compound::new,codec:Some(AttachmentCodec{encode:|d|Ok(d.clone()),decode:|d|Ok(d.clone())}),copy_on_death:true,sync:true};
pub fn sync_display(h:&mut dyn ServerHost,level:LevelRef){
 if level.game_time(h).is_none_or(|t|t%20!=0){return}
 for p in h.players().server_players().into_iter().filter(|p|p.level(h)==Some(level)).collect::<Vec<_>>(){
  let holder=Holder::Player(p.uuid());
  let d=ALTAR.get_existing(h,holder).ok().flatten().unwrap_or_default();
  let mut view=Compound::new();
  if let Some((c,r,dim))=core(&d){
   view=base(c,r,&dim);
   for i in 0..6{if let Some(s)=slot(h,&d,i){let id=s.item().id(h);view.insert(slot_key(i).as_str().into(),Tag::String(id.as_str().into()));}}
  }
  if ALTAR_VIEW.get_existing(h,holder).ok().flatten().unwrap_or_default()!=view{let _=ALTAR_VIEW.set(h,holder,view);}
 }
}
static DISPLAY:Mutex<Option<Vec<Offering>>>=Mutex::new(None);
static DISPLAY_MODELS:Mutex<Option<HashMap<String,ModelRef>>>=Mutex::new(None);
static DISPLAY_INDEX:std::sync::atomic::AtomicUsize=std::sync::atomic::AtomicUsize::new(0);
fn model_id(item:&str)->String{format!("touhou_little_maid:altar/{}",item.replace(':',"_"))}
pub fn models()->Vec<String>{display_models::ITEMS.iter().map(|s|model_id(s)).collect()}
pub fn reset_display(){*DISPLAY_MODELS.lock().unwrap_or_else(|e|e.into_inner())=None;*DISPLAY.lock().unwrap_or_else(|e|e.into_inner())=None;}
fn display_tick(h:&mut dyn ClientHost){
 let entries=(||{
  let p=h.local_player()?;let l=p.level(h)?;
  let d=ALTAR_VIEW.get_existing(h,Holder::Player(p.uuid())).ok().flatten()?;
  let (c,r,dim)=core(&d)?;
  if l.dimension().id(h).as_deref()!=Some(dim.as_str()){return None}
  let center=p.entity().position(h)?;
  if (center[0]-c[0] as f64).abs()>40.||(center[2]-c[2] as f64).abs()>40.{return None}
  let mut v=Vec::new();
  for (i,[x,z]) in POSTS.iter().enumerate(){
   let Some(item)=maid_items::str_tag(&d,slot_key(i).as_str())else{continue};
   let a=at(c,r,*x,2,*z);
   if !l.block(h,a).is_some_and(|b|is_log(&b.id(h))){continue}
   v.push(([a[0] as f64+0.5,a[1] as f64+1.38,a[2] as f64+0.5],item));
  }
  Some(v)
 })().unwrap_or_default();
 // Resolve one requested handle per tick, never call the host under a lock.
 let missing=if entries.is_empty(){None}else{
  let i=DISPLAY_INDEX.fetch_add(1,std::sync::atomic::Ordering::Relaxed)%entries.len();let s=&entries[i].1;
  (display_models::ITEMS.contains(&s.as_str())&&DISPLAY_MODELS.lock().unwrap_or_else(|e|e.into_inner()).as_ref().is_none_or(|m|!m.contains_key(s))).then(||s.clone())
 };
 if let Some(item)=missing{if let Some(id)=Identifier::parse_namespaced(&model_id(&item)){if let Ok(model)=h.render_assets().model(&id){DISPLAY_MODELS.lock().unwrap_or_else(|e|e.into_inner()).get_or_insert_with(HashMap::new).insert(item,model);}}}
 *DISPLAY.lock().unwrap_or_else(|e|e.into_inner())=Some(entries);
}
pub fn render_display(event:&mut RenderLevelStageEvent<'_>){
 if event.stage!=RenderLevelStage::AfterLevel{return}
 let entries=DISPLAY.lock().unwrap_or_else(|e|e.into_inner()).clone().unwrap_or_default();
 let time=(event.view.game_time.rem_euclid(24000) as f32+event.view.partial_tick)*0.06;
 for (i,(mut at,item)) in entries.into_iter().enumerate(){
  let dist=(at[0]-event.view.camera[0]).hypot(at[2]-event.view.camera[2]);if dist>32.{continue}
  let t=time+i as f32*0.65;at[1]+=(t.sin()*0.095) as f64;
  let (sn,cs)=t.sin_cos();let k=0.52;
  let tr=[cs*k,0.,sn*k,-(cs+sn)*k*0.5,0.,k,0.,-k*0.5,-sn*k,0.,cs*k,(sn-cs)*k*0.5];
  let model=DISPLAY_MODELS.lock().unwrap_or_else(|e|e.into_inner()).as_ref().and_then(|m|m.get(&item)).copied();
  if let Some(model)=model{if event.draw.draw_model_instances(model,&[ModelInstance::new(at,tr,0xffffffff,LightCoords::FULL_BRIGHT,Overlay::NONE)]).is_ok(){continue}}
  // Special renderer items and unknown/custom ingredients retain a visible
  // name instead of showing a missing-model cube.
  let name=match item.as_str(){"minecraft:chest"=>"箱子".to_owned(),"minecraft:trapped_chest"=>"陷阱箱".to_owned(),"minecraft:ender_chest"=>"末影箱".to_owned(),"minecraft:shield"=>"盾牌".to_owned(),_=>item.rsplit(':').next().unwrap_or(&item).replace('_'," ")};
  let _=event.draw.text(&WorldText::new(at,name,0xffffe4aa,WorldDepth::Tested).scale(0.62));
 }
}
#[test]fn offering_model_catalog(){assert!(display_models::ITEMS.contains(&"minecraft:diamond"));assert!(display_models::ITEMS.contains(&"touhou_little_maid:film"));assert_eq!(model_id("minecraft:diamond"),"touhou_little_maid:altar/minecraft_diamond");}
