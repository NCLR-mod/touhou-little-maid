//! Original 8a3ac5e9 cake-box textures, hinged panels and staged opening.
//! The pre-existing lossless deferred maid spawn remains the port's reward path.
use mod_api::*;
use std::{collections::{HashMap,HashSet},sync::{Mutex,OnceLock}};
pub const KIND:&str="touhou_little_maid:box";
const OPEN_TICKS:i32=101;
const SOUND:&str="touhou_little_maid:entity.box";
const PARTS:[&str;6]=["bottom","x1","x2","z1","z2","top"];
static STAGE:AttachmentType<i32>=AttachmentType{namespace:"touhou_little_maid",name:"box_stage",default:||0,codec:Some(AttachmentCodec{encode:|n|Ok([("stage".into(),Tag::Int(*n))].into()),decode:|d|match d.get(&"stage".into()){Some(Tag::Int(n))=>Ok((*n).clamp(0,2)),_=>Err(AttachmentError::Decode)}}),copy_on_death:false,sync:true};
// Existing saved timer remains compatible; synchronize sparse progress for animation.
static OPEN_AT:AttachmentType<i32>=AttachmentType{namespace:"touhou_little_maid",name:"box_timer",default:||0,codec:Some(AttachmentCodec{encode:|n|Ok([("time".into(),Tag::Int(*n))].into()),decode:|d|match d.get(&"time".into()){Some(Tag::Int(n))=>Ok((*n).clamp(0,OPEN_TICKS)),_=>Err(AttachmentError::Decode)}}),copy_on_death:false,sync:true};
static TEXTURE:AttachmentType<i32>=AttachmentType{namespace:"touhou_little_maid",name:"box_texture",default:||1,codec:Some(AttachmentCodec{encode:|n|Ok([("texture".into(),Tag::Int(*n))].into()),decode:|d|match d.get(&"texture".into()){Some(Tag::Int(n))=>Ok(variant(*n)),_=>Err(AttachmentError::Decode)}}),copy_on_death:false,sync:true};
static BURST:OnceLock<ParticleKey>=OnceLock::new();
pub fn register(r:&mut dyn Registrar){let _=BURST.set(r.particle_key("minecraft:explosion"));}
fn variant(n:i32)->i32{n.clamp(1,7)}
fn mesh_id(n:i32,i:usize)->String{format!("touhou_little_maid:fairy/box_{}_{}",variant(n),PARTS[i])}
fn angle(progress:f32)->f32{(0.023998277_f32*progress.clamp(0.,60.)).to_degrees()}
fn elapsed(remaining:i32)->i32{(OPEN_TICKS-remaining.clamp(0,OPEN_TICKS)).clamp(0,60)}
#[derive(Clone,Copy)]
struct Opening{uuid:u128,level:LevelRef,end:i64}
static OPEN:Mutex<Option<HashMap<u32,Opening>>>=Mutex::new(None);
pub fn reset(){*OPEN.lock().unwrap_or_else(|e|e.into_inner())=None;}
pub fn forget(id:u32){if let Some(m)=OPEN.lock().unwrap_or_else(|e|e.into_inner()).as_mut(){m.remove(&id);}}
fn track(h:&mut dyn ServerHost,e:EntityRef,remaining:i32){
 let (Some(uuid),Some(level))=(e.uuid(h),e.level(h))else{return};
 let Some(now)=level.game_time(h)else{return};
 OPEN.lock().unwrap_or_else(|e|e.into_inner()).get_or_insert_with(HashMap::new).insert(e.id(),Opening{uuid,level,end:now.saturating_add(i64::from(remaining.clamp(0,OPEN_TICKS)))});
}
pub fn join(h:&mut dyn ServerHost,e:EntityRef){
 if let Some(m)=h.mob(e){let _=m.set_no_ai(h,true);let _=m.set_persistence_required(h);let _=m.set_can_pick_up_loot(h,false);}
 let _=e.set_invulnerable(h,true);let holder=Holder::Entity(e.id());
 if TEXTURE.get_existing(h,holder).is_ok_and(|v|v.is_none()){
  if let Some(level)=e.level(h){if let Some(n)=level.with_random(h,|r|r.next_int_bound(8).unwrap_or(0)){let _=TEXTURE.set(h,holder,variant(n));}}
 }
 forget(e.id());
 if STAGE.get_existing(h,holder).ok().flatten()==Some(2){let remaining=OPEN_AT.get_existing(h,holder).ok().flatten().unwrap_or(OPEN_TICKS);track(h,e,remaining);}
}
fn release(h:&mut dyn ServerHost,e:EntityRef,manual:bool)->bool{
 let (Some(at),Some(l))=(e.position(h),e.level(h))else{return false};
 let Some(maid)=l.spawn_mob(h,super::MAID,at,SpawnReason::MobSummoned)else{return false};
 if !e.discard(h){let _=maid.discard(h);return false}
 forget(e.id());
 if let Some(key)=BURST.get(){l.send_particles(h,&ParticleOptions::simple(*key),None,[at[0],at[1]+0.25,at[2]],[1.,1.,1.],0.2,20);}
 // The pinned entity loot is exactly one native paper, not a random gift.
 if let Some(key)=Identifier::parse_namespaced("minecraft:paper").and_then(|id|h.item_key(&id)){
  if let Some(paper)=ItemStack::new(key,1){let _=l.spawn_item(h,at[0],at[1]+0.25,at[2],paper,10);}
 }
 if manual{let _=maid.play_sound(h,SOUND,3.,2.);}
 true
}
pub fn interact(h:&mut dyn ServerHost,e:EntityRef,p:PlayerRef,hand:Hand)->bool{
 if hand!=Hand::Main||p.is_spectator(h)!=Some(false)||p.is_fake(h)!=Some(false)||p.level(h)!=e.level(h){return true}
 let holder=Holder::Entity(e.id());let Ok(stage)=STAGE.get_existing(h,holder)else{return true};let stage=stage.unwrap_or(0);
 if stage>=2{return release(h,e,true)}
 // Before enabling the timed stage, require its saved countdown to exist.
 if stage==1&&OPEN_AT.set(h,holder,OPEN_TICKS).is_err(){return true}
 if STAGE.set(h,holder,stage+1).is_err(){return true}
 if stage==1{track(h,e,OPEN_TICKS);}
 let _=e.play_sound(h,SOUND,3.,1.);
 true
}
/// Only open boxes are serviced: no whole-world or per-player area scan.
pub fn tick_level(h:&mut dyn ServerHost,level:LevelRef){
 let Some(now)=level.game_time(h)else{return};
 let pending:Vec<_>=OPEN.lock().unwrap_or_else(|e|e.into_inner()).as_ref().map(|m|m.iter().filter(|(_,o)|o.level==level).map(|(&id,&o)|(id,o)).collect()).unwrap_or_default();
 for (id,o) in pending{
  let Some(e)=h.entity(id).filter(|e|e.uuid(h)==Some(o.uuid)&&e.level(h)==Some(level)&&e.kind(h).is_some_and(|k|k.id(h)==KIND))else{forget(id);continue};
  let holder=Holder::Entity(id);if STAGE.get_existing(h,holder).ok().flatten()!=Some(2){forget(id);continue}
  let remaining=o.end.saturating_sub(now).clamp(0,i64::from(OPEN_TICKS))as i32;
  if remaining==0{
   // Retry failed native spawn on a bounded cadence; never remove reward on refusal.
   if now==o.end||now%5==0{if !release(h,e,false){let _=OPEN_AT.set(h,holder,0);}}
  }else if remaining%5==0{let _=OPEN_AT.set(h,holder,remaining);}
 }
}

static MESH:Mutex<Option<[[Option<ModelRef>;6];7]>>=Mutex::new(None);
#[derive(Clone,Copy)]
struct Visual{variant:i32,stage:i32,remaining:i32,progress:i32}
static CLIENT:Mutex<Option<HashMap<u32,Visual>>>=Mutex::new(None);
static SEEN:Mutex<Option<HashSet<u32>>>=Mutex::new(None);
pub fn models()->Vec<String>{(1..=7).flat_map(|n|(0..6).map(move|i|mesh_id(n,i))).collect()}
pub fn reset_client(){*CLIENT.lock().unwrap_or_else(|e|e.into_inner())=None;*SEEN.lock().unwrap_or_else(|e|e.into_inner())=None;}
pub fn refresh(h:&dyn ClientHost){
 let rows=std::array::from_fn(|n|std::array::from_fn(|i|Identifier::parse_namespaced(&mesh_id(n as i32+1,i)).and_then(|id|h.render_assets().model(&id).ok())));
 *MESH.lock().unwrap_or_else(|e|e.into_inner())=Some(rows);reset_client();
}
fn advance(previous:Option<Visual>,variant:i32,stage:i32,remaining:i32)->Visual{
 let progress=if stage!=2{0}else{
  let received=elapsed(remaining);
  previous.filter(|v|v.stage==2&&v.variant==variant&&remaining<=v.remaining).map_or(received,|v|received.max((v.progress+1).min(60)))
 };
 Visual{variant,stage,remaining,progress}
}
pub fn client_tick(h:&mut dyn ClientHost){
 let seen=SEEN.lock().unwrap_or_else(|e|e.into_inner()).take().unwrap_or_default();
 let prev=CLIENT.lock().unwrap_or_else(|e|e.into_inner()).take().unwrap_or_default();
 let mut next=HashMap::new();
 for id in seen.into_iter().take(256){
  let Some(e)=h.entity(id).filter(|e|e.kind(h).is_some_and(|k|k.id(h)==KIND))else{continue};
  let holder=Holder::Entity(e.id());let n=variant(TEXTURE.get_existing(h,holder).ok().flatten().unwrap_or(1));
  let stage=STAGE.get_existing(h,holder).ok().flatten().unwrap_or(0);
  let remaining=OPEN_AT.get_existing(h,holder).ok().flatten().unwrap_or(OPEN_TICKS);
  next.insert(id,advance(prev.get(&id).copied(),n,stage,remaining));
 }
 *CLIENT.lock().unwrap_or_else(|e|e.into_inner())=Some(next);
}
pub struct Renderer;
impl EntityRenderer for Renderer{
 fn submit(&self,e:&EntityRenderState,d:&mut dyn BlockEntityDrawContext)->Result<(),String>{
  SEEN.lock().unwrap_or_else(|e|e.into_inner()).get_or_insert_with(HashSet::new).insert(e.id);
  let v=CLIENT.lock().unwrap_or_else(|e|e.into_inner()).as_ref().and_then(|m|m.get(&e.id)).copied().unwrap_or(Visual{variant:1,stage:0,remaining:OPEN_TICKS,progress:0});
  let row=MESH.lock().unwrap_or_else(|e|e.into_inner()).as_ref().map(|r|r[(variant(v.variant)-1)as usize]).ok_or("cake box mesh not ready")?;
  let [Some(bottom),Some(x1),Some(x2),Some(z1),Some(z2),Some(top)]=row else{return Err("cake box part missing".into())};
  // Original model's signed pivots transformed consistently with the existing
  // Bedrock-to-OBJ conversion (-x,+y,-z)/16. No extra yaw rotation.
  let a=if v.stage==2{angle(v.progress as f32+e.age.fract())}else{0.};
  d.model(bottom,0xffffffff).map_err(|err|format!("{err:?}"))?;
  for (m,axis,s,pivot) in [(x1,[1.,0.,0.],1.,[0.,0.5/16.,14.5/16.]),(x2,[1.,0.,0.],-1.,[0.,0.5/16.,-14.5/16.]),(z1,[0.,0.,1.],1.,[-14.5/16.,0.5/16.,0.]),(z2,[0.,0.,1.],-1.,[14.5/16.,0.5/16.,0.])]{d.push();d.rotate_about(axis,s*a,pivot);let r=d.model(m,0xffffffff);d.pop();r.map_err(|err|format!("{err:?}"))?;}
  if v.stage==0{d.model(top,0xffffffff).map_err(|err|format!("{err:?}"))?;}
  Ok(())
 }
}
#[test]fn original_box_source_texture_and_hinge_limits(){
 assert_eq!((0..8).map(variant).collect::<Vec<_>>(),vec![1,1,2,3,4,5,6,7]);
 assert_eq!(models().len(),42);assert_eq!(angle(0.),0.);assert!((angle(60.)-82.5).abs()<0.01);assert_eq!(angle(100.),angle(60.));
}
#[test]fn synced_box_clock_interpolates_without_regression(){
 let a=advance(None,2,1,101);assert_eq!(a.progress,0);
 let b=advance(Some(a),2,2,101);assert_eq!(b.progress,0);
 let c=advance(Some(b),2,2,101);assert_eq!(c.progress,1);
 let d=advance(Some(c),2,2,91);assert_eq!(d.progress,10);
 let e=advance(Some(d),2,2,96);assert_eq!(e.progress,5); // new epoch/reload
 assert_eq!(advance(Some(e),2,2,0).progress,60);assert_eq!(advance(Some(e),2,0,101).progress,0);
}
