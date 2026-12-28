//! Authentic built-in model catalog, with stable save IDs and lazy native OBJ
//! animation. Geometry/UVs are offline-converted from original authored assets.
use mod_api::*;
use std::{collections::{HashMap,HashSet},sync::{Mutex,atomic::{AtomicUsize,Ordering::Relaxed}}};
mod catalog { include!("skin_catalog.rs"); }
use catalog::{COUNT,PART_COUNT,IDS,LABELS,PARTS,PIVOTS,PRESENT};
pub const MAX_MODEL:i32=COUNT as i32;
pub const PAGE_SIZE:usize=9;
pub fn pages()->usize{(COUNT+1).div_ceil(PAGE_SIZE)}
pub static MODEL:AttachmentType<i32>=AttachmentType{namespace:"touhou_little_maid",name:"builtin_maid_model",default:||0,codec:Some(AttachmentCodec{encode:|v|Ok([("model".into(),Tag::Int(*v))].into()),decode:|d|match d.get(&"model".into()){Some(Tag::Int(n))=>Ok((*n).clamp(0,MAX_MODEL)),_=>Err(AttachmentError::Decode)}}),copy_on_death:false,sync:true};
pub fn name(n:i32)->&'static str{if !(1..=MAX_MODEL).contains(&n){"酒狐"}else{LABELS[(n-1) as usize]}}
pub fn page_model(page:usize,cell:usize)->Option<i32>{if page>=pages()||cell>=PAGE_SIZE{return None}let n=page*PAGE_SIZE+cell;(n<=MAX_MODEL as usize).then_some(n as i32)}
pub fn chosen(h:&mut dyn ServerHost,id:u32)->i32{MODEL.get_existing(h,Holder::Entity(id)).ok().flatten().unwrap_or(0).clamp(0,MAX_MODEL)}
pub fn choose(h:&mut dyn ServerHost,e:EntityRef,n:i32)->i32{if !(0..=MAX_MODEL).contains(&n){return chosen(h,e.id())}if MODEL.set(h,Holder::Entity(e.id()),n).is_ok(){n}else{chosen(h,e.id())}}
pub fn cycle(h:&mut dyn ServerHost,e:EntityRef,back:bool)->i32{let current=chosen(h,e.id());let next=(current+if back{MAX_MODEL}else{1})%(MAX_MODEL+1);choose(h,e,next)}
fn id(i:usize,j:usize)->String{format!("touhou_little_maid:original_skins/{}_{}",IDS[i],PARTS[j])}
pub fn models()->Vec<String>{(0..COUNT).flat_map(|i|(0..PART_COUNT).filter(move |j|PRESENT[i][*j]).map(move|j|id(i,j))).collect()}
static HANDLES:Mutex<[[Option<ModelRef>;PART_COUNT];COUNT]>=Mutex::new([[None;PART_COUNT];COUNT]);
static INDEX:AtomicUsize=AtomicUsize::new(0);
type Look=(usize,[Option<ItemStack>;2]);
static STATE:Mutex<Option<HashMap<u32,Look>>>=Mutex::new(None);
pub fn reset(){*HANDLES.lock().unwrap_or_else(|e|e.into_inner())=[[None;PART_COUNT];COUNT];INDEX.store(0,Relaxed);*STATE.lock().unwrap_or_else(|e|e.into_inner())=None;}
pub fn client_tick(h:&mut dyn ClientHost,seen:&HashSet<u32>){
 let mut states=HashMap::new();let mut desired=Vec::new();
 for &eid in seen.iter().take(128){
  let n=MODEL.get_existing(h,Holder::Entity(eid)).ok().flatten().unwrap_or(0);
  if !(1..=MAX_MODEL).contains(&n){continue}
  let i=(n-1) as usize;if !desired.contains(&i){desired.push(i)}
  let hands=h.entity(eid).and_then(|e|h.living(e)).map(|l|[l.equipment(h,EquipmentSlot::MainHand),l.equipment(h,EquipmentSlot::OffHand)]).unwrap_or_default();
  states.insert(eid,(i,hands));
 }
 // One actual requested mesh lookup per tick, not a scan of the entire pack.
 // Fallback to the base rig until every part of a requested skin is ready.
 let missing={let rows=HANDLES.lock().unwrap_or_else(|e|e.into_inner());desired.into_iter().flat_map(|i|(0..PART_COUNT).filter(move|j|PRESENT[i][*j]).map(move|j|(i,j))).filter(|(i,j)|rows[*i][*j].is_none()).collect::<Vec<_>>()};
 if !missing.is_empty(){let(i,j)=missing[INDEX.fetch_add(1,Relaxed)%missing.len()];if let Some(id)=Identifier::parse_namespaced(&id(i,j)){if let Ok(m)=h.render_assets().model(&id){HANDLES.lock().unwrap_or_else(|e|e.into_inner())[i][j]=Some(m);}}}
 *STATE.lock().unwrap_or_else(|e|e.into_inner())=Some(states);
}
pub fn render(e:&EntityRenderState,wait:bool,d:&mut dyn BlockEntityDrawContext)->Option<Result<(),ModelError>>{
 let (idx,hands)=STATE.lock().unwrap_or_else(|e|e.into_inner()).as_ref()?.get(&e.id)?.clone();
 let mesh=HANDLES.lock().unwrap_or_else(|e|e.into_inner())[idx];
 if (0..PART_COUNT).any(|k|PRESENT[idx][k]&&mesh[k].is_none()){return None}
 let yaw=e.living.map_or(e.yaw,|l|l.body_rot);let head=e.living.map_or(0.,|l|l.y_rot);let pitch=e.living.map_or(e.pitch,|l|l.x_rot);
 let walk=e.living.map_or(0.,|l|(l.walk_animation_pos*0.6662).sin()*l.walk_animation_speed.clamp(0.,1.)*32.);
 d.push();d.rotate_about([0.,1.,0.],-yaw,[0.;3]);if wait{d.translate([0.,-0.23,0.]);}
 let result=(||{
  for k in 0..PART_COUNT{
   let Some(model)=mesh[k]else{continue};d.push();let pivot=PIVOTS[idx][k];
   match k{
    0=>{d.rotate_about([0.,1.,0.],-head.clamp(-75.,75.),pivot);d.rotate_about([1.,0.,0.],-pitch.clamp(-45.,45.),pivot);},
    2|3=>{let sign=if k==2{1.}else{-1.};d.rotate_about([1.,0.,0.],if wait{35.}else{walk*sign},pivot);},
    4|5=>{let sign=if k==4{1.}else{-1.};d.rotate_about([1.,0.,0.],if wait{-80.}else{-walk*sign},pivot);},
    6|7=>{let sign=if k==6{1.}else{-1.};d.rotate_about([0.,1.,0.],(e.age*0.30).sin()*12.*sign,pivot);},
    8=>{d.translate([0.,(e.age*0.12).sin()*0.055,0.]);},
    9=>{d.rotate_about([0.,1.,0.],(e.age*0.12).sin()*10.,pivot);},
    _=>{}
   }
   let r=d.model(model,0xffffffff);
   if r.is_ok()&&(2..=3).contains(&k){if let Some(stack)=&hands[k-2]{d.push();d.translate([pivot[0],0.59,0.03]);d.rotate_about([1.,0.,0.],-90.,[0.;3]);let _=d.item(stack,if k==2{ItemDisplayContext::ThirdPersonRightHand}else{ItemDisplayContext::ThirdPersonLeftHand},Some(yaw),e.id as i32);d.pop();}}
   d.pop();r?;
  }
  Ok::<(),ModelError>(())
 })();d.pop();Some(result)
}
#[test]fn original_model_cycle_wraps(){
 assert_eq!(name(0),"酒狐");assert_eq!(name(1),"博丽灵梦");assert_eq!(name(3),"十六夜咲夜");
 assert_eq!(name(16),"古明地觉");assert_eq!(name(17),"酒狐女仆");assert_eq!(name(18),"皋月");
 assert_eq!(MAX_MODEL,20);assert!(models().len()>107);assert_eq!(pages(),3);
 assert_eq!((0+MAX_MODEL)%(MAX_MODEL+1),20);assert_eq!((20+1)%(MAX_MODEL+1),0);
}
#[test]fn picker_has_every_model_once(){
 let found:Vec<i32>=(0..pages()).flat_map(|p|(0..PAGE_SIZE).filter_map(move|c|page_model(p,c))).collect();
 assert_eq!(found,(0..=MAX_MODEL).collect::<Vec<_>>());assert_eq!(page_model(2,2),Some(20));assert_eq!(page_model(2,3),None);
}
