//! The server owns voice selection and cooldowns; clients only render synced bubbles.
use mod_api::*;
use super::voice_clips;
use std::{collections::{HashMap,HashSet},sync::Mutex};
const PREFIX:&str="nclr.touhou_little_maid.";
const IDLE:i32=1;const HURT:i32=2;const DEATH:i32=3;const TAMED:i32=4;const FACE:i32=5;
const STICKERS:[u8;11]=[1,2,4,7,8,12,13,14,15,18,19];
#[derive(Clone,Copy,Default)]
struct Bubble {kind:i32, end:i64, sticker:u8, face:u8}
static BUBBLE:AttachmentType<Bubble>=AttachmentType{
 namespace:"touhou_little_maid",name:"speech",default:Bubble::default,copy_on_death:false,sync:true,
 codec:Some(AttachmentCodec{
  encode:|b|Ok([("kind".into(),Tag::Int(b.kind)),("end".into(),Tag::Long(b.end)),("sticker".into(),Tag::Byte(b.sticker as i8)),("face".into(),Tag::Byte(b.face as i8))].into()),
  decode:|d|{let Some(Tag::Int(kind))=d.get(&"kind".into()) else{return Err(AttachmentError::Decode)};let Some(Tag::Long(end))=d.get(&"end".into()) else{return Err(AttachmentError::Decode)};
    let sticker=match d.get(&"sticker".into()){Some(Tag::Byte(n))=>*n as u8,_=>0}; let face=match d.get(&"face".into()){Some(Tag::Byte(n))=>*n as u8,_=>0};Ok(Bubble{kind:*kind,end:*end,sticker,face})}
 })
};
#[derive(Clone,Copy)]
struct Timer{next:i64,last_hurt:i64,until:i64,seq:u32}
#[derive(Default)]
struct ServerState{timers:HashMap<u32,Timer>,hurt:HashSet<u32>,ambient_after:i64}
static SERVER:Mutex<Option<ServerState>>=Mutex::new(None);
static CLIENT:Mutex<Option<HashMap<u32,Bubble>>>=Mutex::new(None);
static HANDLES:Mutex<Option<HashMap<u8,ModelRef>>>=Mutex::new(None);
fn now(host:&dyn Host,e:EntityRef)->Option<i64>{e.level(host)?.game_time(host)}
fn spread(id:u32,seq:u32)->u32{let mut v=id.wrapping_mul(0x9e3779b9).wrapping_add(seq.wrapping_mul(0x85ebca6b));v^=v>>16;v=v.wrapping_mul(0x7feb352d);v^(v>>15)}
fn gap(id:u32,seq:u32)->i64{1800+(spread(id,seq)%1201) as i64}
fn timer(id:u32,t:i64)->Timer{Timer{next:t+gap(id,0),last_hurt:t-100,until:t,seq:0}}
fn emit(host:&mut dyn ServerHost,e:EntityRef,t:i64,kind:i32,sticker:u8,face:u8,test:bool){
 let (clips,volume)=match kind {
  IDLE=>(voice_clips::IDLE,0.65),
  HURT=>(voice_clips::HURT,0.9),
  DEATH=>(voice_clips::DEATH,0.9),
  TAMED=>(voice_clips::TAMED,0.85),
  _=>(&[][..],0.)
 };
 if kind!=FACE && super::maid_inventory::muted(host,e.id()){return;}
 let config=super::maid_subconfig::read(host,e.id()).unwrap_or_default();
 let duration=if clips.is_empty(){65}else{
  let (sound,dt)=clips[(spread(e.id(),t as u32) as usize)%clips.len()];
  if super::maid_subconfig::sound_allowed(config.sound,spread(e.id()^0xdeadbeef,t as u32),test){
   if !e.play_sound(host,sound,volume,1.){return;}
  }
  dt.max(25)
 };
 if config.chat {let _=BUBBLE.set(host,Holder::Entity(e.id()),Bubble{kind,end:t+duration,sticker,face});}
 else {clear_bubble(host,e);}
}
pub fn join(host:&mut dyn ServerHost,e:EntityRef){
 let t=now(host,e).unwrap_or(0);let mut g=SERVER.lock().unwrap_or_else(|e|e.into_inner());let s=g.get_or_insert_with(ServerState::default);
 s.timers.insert(e.id(),timer(e.id(),t));s.hurt.remove(&e.id());drop(g);
 let _=BUBBLE.remove(host,Holder::Entity(e.id()));
}
pub fn clear_bubble(host:&mut dyn ServerHost,e:EntityRef){if BUBBLE.get_existing(host,Holder::Entity(e.id())).ok().flatten().is_some(){let _=BUBBLE.remove(host,Holder::Entity(e.id()));}}
pub fn leave(id:u32){let mut g=SERVER.lock().unwrap_or_else(|e|e.into_inner());if let Some(s)=g.as_mut(){s.timers.remove(&id);s.hurt.remove(&id);if s.timers.is_empty(){s.ambient_after=0;}}}
pub fn queue_hurt(id:u32){let mut g=SERVER.lock().unwrap_or_else(|e|e.into_inner());g.get_or_insert_with(ServerState::default).hurt.insert(id);}
fn nearby(host:&dyn Host,e:EntityRef)->bool{
 let Some(at)=e.position(host)else{return false};let Some(level)=e.level(host)else{return false};
 level.online_players(host).unwrap_or_default().iter().any(|p|p.entity().position(host).is_some_and(|to|(0..3).map(|i|(at[i]-to[i]).powi(2)).sum::<f64>()<144.))
}
pub fn tick(host:&mut dyn ServerHost,e:EntityRef){
 let Some(t)=now(host,e)else{return};let id=e.id();let near=nearby(host,e);
 let mut g=SERVER.lock().unwrap_or_else(|e|e.into_inner());let s=g.get_or_insert_with(ServerState::default);
 let hit=s.hurt.remove(&id);let a=s.timers.entry(id).or_insert_with(||timer(id,t));
 let mut trigger=None;
 if hit && t-a.last_hurt>=30 {
   a.last_hurt=t;a.until=t+55;a.next=t+gap(id,a.seq);a.seq=a.seq.wrapping_add(1);
   trigger=Some((HURT,if a.seq%3==0 {1}else{0},0));
 } else if t>=a.next && t>=a.until && near && t>=s.ambient_after {
   a.seq=a.seq.wrapping_add(1);let r=spread(id,a.seq);
   a.next=t+gap(id,a.seq);a.until=t+100;s.ambient_after=t+600;
   if r%4==0 {trigger=Some((FACE,[7,8,12,13,14,18,19][(r as usize/4)%7],((r/4)%4+1) as u8));}
   else if r%4==1{trigger=Some((FACE,0,((r/4)%4+1) as u8));}
   else {trigger=Some((IDLE,if r%5==0{7}else{0},0));}
 }
 drop(g);
 if let Some((k,st,face))=trigger{emit(host,e,t,k,st,face,false);}
 else if BUBBLE.get_existing(host,Holder::Entity(id)).ok().flatten().is_some_and(|b|t>=b.end){let _=BUBBLE.remove(host,Holder::Entity(id));}
}
fn immediate(host:&mut dyn ServerHost,e:EntityRef,kind:i32,sticker:u8,force:bool,test:bool){
 let Some(t)=now(host,e)else{return};let id=e.id();
 let mut g=SERVER.lock().unwrap_or_else(|e|e.into_inner());let s=g.get_or_insert_with(ServerState::default);
 let a=s.timers.entry(id).or_insert_with(||timer(id,t));
 if !force&&t<a.until{return;}
 a.next=t+gap(id,a.seq);a.until=t+110;a.seq=a.seq.wrapping_add(1);s.hurt.remove(&id);drop(g);
 emit(host,e,t,kind,sticker,0,test);
}
pub fn preview(host:&mut dyn ServerHost,e:EntityRef){immediate(host,e,IDLE,0,false,true);}
pub fn tamed(host:&mut dyn ServerHost,e:EntityRef){immediate(host,e,TAMED,12,true,false);}
pub fn death(host:&mut dyn ServerHost,e:EntityRef){immediate(host,e,DEATH,15,true,false);}
fn key(b:Bubble)->&'static str{match b.kind{IDLE=>"speech_idle",HURT=>"speech_hurt",DEATH=>"speech_death",TAMED=>"speech_tamed",_=>match b.face{1=>"speech_hello",2=>"speech_calm",3=>"speech_happy",_=>"speech_shy"}}}
pub fn client_tick(host:&mut dyn ClientHost,seen:&HashSet<u32>){
 let mut active=HashMap::new();
 for id in seen{
  if let Some(b)=BUBBLE.get_existing(host,Holder::Entity(*id)).ok().flatten(){
   if host.entity(*id).and_then(|e|now(host,e)).is_some_and(|t|t<b.end && b.end-t<180){active.insert(*id,b);}
  }
 }
 *CLIENT.lock().unwrap_or_else(|e|e.into_inner())=Some(active);
}
pub fn name_tag(host:&dyn ClientHost,event:&mut RenderNameTagEvent<'_>){
 if event.kind!=super::MAID{return}
 let Some(b)=CLIENT.lock().unwrap_or_else(|e|e.into_inner()).as_ref().and_then(|m|m.get(&event.entity_id)).copied()else{return};
 // Engine supplies the vanilla camera-facing, depth-aware nameplate/background.
 let fallback=match b.kind{IDLE=>"♪",HURT=>"(>_<)",DEATH=>"...",TAMED=>"(≧▽≦)",_=>"(｡･ω･｡)"};
 *event.text=Some(host.translate(&format!("{PREFIX}{}",key(b))).unwrap_or_else(||fallback.to_owned()));event.visible=true;
}
fn model_name(i:u8)->String{format!("touhou_little_maid:maid/emoji_{i:02}")}
pub fn models()->Vec<String>{STICKERS.iter().map(|i|model_name(*i)).collect()}
pub fn refresh(host:&dyn ClientHost){
 let handles=STICKERS.iter().filter_map(|i|Identifier::parse_namespaced(&model_name(*i)).and_then(|k|host.render_assets().model(&k).ok()).map(|h|(*i,h))).collect();
 *HANDLES.lock().unwrap_or_else(|e|e.into_inner())=Some(handles);
}
pub fn render_stickers(host:&dyn ClientHost,event:&mut RenderLevelStageEvent<'_>){
 if event.stage!=RenderLevelStage::AfterLevel{return;}
 let g=CLIENT.lock().unwrap_or_else(|e|e.into_inner());let Some(active)=g.as_ref()else{return};
 let h=HANDLES.lock().unwrap_or_else(|e|e.into_inner());let Some(handles)=h.as_ref()else{return};
 for (id,b) in active{
  let Some(model)=handles.get(&b.sticker)else{continue};let Some(e)=host.entity(*id)else{continue};let Some(mut p)=e.position(host)else{continue};
  p[1]+=2.65;
  let dx=event.view.camera[0]-p[0];let dz=event.view.camera[2]-p[2];let dist=dx.hypot(dz);
  if dist>20.||dist<0.05{continue;}
  let c=(dz/dist) as f32;let s=(dx/dist) as f32;let w=0.58;
  // Camera-facing, centered plane above the native nameplate, depth tested.
  let tr=[c*w,0.,s*w,-(c+s)*w*0.5,0.,w,0.,0.,-s*w,0.,c*w,(s-c)*w*0.5];
  let _=event.draw.draw_model_instances(*model,&[ModelInstance::new(p,tr,0xffffffff,LightCoords::FULL_BRIGHT,Overlay::NONE)]);
 }
}
