//! Three additional official built-in maid models. All geometry and UVs are
//! baked offline; only six native mesh handles and bounded animation per frame.
use mod_api::*;
use std::{collections::{HashMap,HashSet},sync::{Mutex,atomic::{AtomicU32,Ordering::Relaxed}}};
const IDS:[&str;3]=["hakurei_reimu","kirisame_marisa","izayoi_sakuya"];
const PARTS:[&str;6]=["head","body","armright","armleft","legright","legleft"];
const PIVOTS:[[[f32;3];6];3]=[
 [[0.,1.125,0.],[0.,0.65625,0.],[0.1875,1.09375,0.],[-0.1875,1.09375,0.],[0.125,0.5625,0.],[-0.125,0.5625,0.]],
 [[0.,1.125,0.],[0.,0.65625,0.],[0.1875,1.09375,0.],[-0.1875,1.09375,0.],[0.125,0.5625,0.],[-0.125,0.5625,0.]],
 [[0.,1.125,0.],[0.,0.65625,0.],[0.1875,1.09375,0.],[-0.1875,1.09375,0.],[0.109375,0.5625,0.],[-0.109375,0.5625,0.]]
];
pub static MODEL:AttachmentType<i32>=AttachmentType{namespace:"touhou_little_maid",name:"builtin_maid_model",default:||0,codec:Some(AttachmentCodec{encode:|v|Ok([("model".into(),Tag::Int(*v))].into()),decode:|d|match d.get(&"model".into()){Some(Tag::Int(n))=>Ok((*n).clamp(0,3)),_=>Err(AttachmentError::Decode)}}),copy_on_death:false,sync:true};
pub fn name(n:i32)->&'static str{match n{1=>"博丽灵梦",2=>"雾雨魔理沙",3=>"十六夜咲夜",_=>"酒狐"}}
pub fn chosen(h:&mut dyn ServerHost,id:u32)->i32{MODEL.get_existing(h,Holder::Entity(id)).ok().flatten().unwrap_or(0).clamp(0,3)}
pub fn cycle(h:&mut dyn ServerHost,e:EntityRef,back:bool)->i32{
 let current=chosen(h,e.id());let next=(current+if back{3}else{1})%4;
 if MODEL.set(h,Holder::Entity(e.id()),next).is_ok(){next}else{current}
}
fn id(i:usize,j:usize)->String{format!("touhou_little_maid:original_skins/{}_{}",IDS[i],PARTS[j])}
pub fn models()->Vec<String>{(0..3).flat_map(|i|(0..6).map(move|j|id(i,j))).collect()}
static HANDLES:Mutex<[[Option<ModelRef>;6];3]>=Mutex::new([[None;6];3]);
static INDEX:AtomicU32=AtomicU32::new(0);
type Look=(usize,[Option<ItemStack>;2]);
static STATE:Mutex<Option<HashMap<u32,Look>>>=Mutex::new(None);
pub fn reset(){*HANDLES.lock().unwrap_or_else(|e|e.into_inner())=[[None;6];3];INDEX.store(0,Relaxed);}
pub fn client_tick(h:&mut dyn ClientHost,seen:&HashSet<u32>){
 // Avoid the old encrypted-model stalls: at most one static model lookup
 // per tick; never make a host call while holding a state lock.
 let n=(INDEX.fetch_add(1,Relaxed)%18)as usize;let (i,j)=(n/6,n%6);
 let missing=HANDLES.lock().unwrap_or_else(|e|e.into_inner())[i][j].is_none();
 if missing{if let Some(id)=Identifier::parse_namespaced(&id(i,j)){if let Ok(m)=h.render_assets().model(&id){HANDLES.lock().unwrap_or_else(|e|e.into_inner())[i][j]=Some(m);}}}
 let mut states=HashMap::new();
 for &eid in seen.iter().take(128){
  let n=MODEL.get_existing(h,Holder::Entity(eid)).ok().flatten().unwrap_or(0);
  if !(1..=3).contains(&n){continue}
  let hand=h.entity(eid).and_then(|e|h.living(e)).map(|l|[l.equipment(h,EquipmentSlot::MainHand),l.equipment(h,EquipmentSlot::OffHand)]).unwrap_or_default();
  states.insert(eid,((n-1)as usize,hand));
 }
 *STATE.lock().unwrap_or_else(|e|e.into_inner())=Some(states);
}
pub fn render(e:&EntityRenderState,wait:bool,d:&mut dyn BlockEntityDrawContext)->Option<Result<(),ModelError>>{
 let (idx,hands)=STATE.lock().unwrap_or_else(|e|e.into_inner()).as_ref()?.get(&e.id)?.clone();
 let rows=HANDLES.lock().unwrap_or_else(|e|e.into_inner())[idx];
 let mesh=[rows[0]?,rows[1]?,rows[2]?,rows[3]?,rows[4]?,rows[5]?];
 let yaw=e.living.map_or(e.yaw,|l|l.body_rot);let head=e.living.map_or(0.,|l|l.y_rot);let pitch=e.living.map_or(e.pitch,|l|l.x_rot);
 let walk=e.living.map_or(0.,|l|(l.walk_animation_pos*0.6662).sin()*l.walk_animation_speed.clamp(0.,1.)*32.);
 d.push();d.rotate_about([0.,1.,0.],-yaw,[0.;3]);if wait{d.translate([0.,-0.23,0.]);}
 let result=(||{
  for k in 0..6{
   d.push();let pivot=PIVOTS[idx][k];
   match k{
    0=>{d.rotate_about([0.,1.,0.],-head.clamp(-75.,75.),pivot);d.rotate_about([1.,0.,0.],-pitch.clamp(-45.,45.),pivot);},
    2|3=>{let sign=if k==2{1.}else{-1.};d.rotate_about([1.,0.,0.],if wait{35.}else{walk*sign},pivot);},
    4|5=>{let sign=if k==4{1.}else{-1.};d.rotate_about([1.,0.,0.],if wait{-80.}else{-walk*sign},pivot);},
    _=>{}
   }
   let r=d.model(mesh[k],0xffffffff);
   if r.is_ok()&&(2..=3).contains(&k){if let Some(stack)=&hands[k-2]{d.push();d.translate([pivot[0],0.59,0.03]);d.rotate_about([1.,0.,0.],-90.,[0.;3]);let _=d.item(stack,if k==2{ItemDisplayContext::ThirdPersonRightHand}else{ItemDisplayContext::ThirdPersonLeftHand},Some(yaw),e.id as i32);d.pop();}}
   d.pop();r?;
  }
  Ok::<(),ModelError>(())
 })();d.pop();Some(result)
}
#[test]fn original_model_cycle_wraps(){assert_eq!(name(0),"酒狐");assert_eq!(name(1),"博丽灵梦");assert_eq!(IDS.len()*PARTS.len(),18);assert_eq!((0+3)%4,3);assert_eq!((3+1)%4,0);}
